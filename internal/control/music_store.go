package control

import (
	"context"
	"encoding/json"
	"fmt"
	"time"
)

// dirty marks a guild's player for persistence by flushLoop.
func (m *Music) dirty(guild string) {
	m.dirtyMu.Lock()
	m.dirtySet[guild] = true
	m.dirtyMu.Unlock()
}

func (m *Music) flushLoop(ctx context.Context) {
	tick := time.NewTicker(2 * time.Second)
	defer tick.Stop()
	positions := time.NewTicker(15 * time.Second)
	defer positions.Stop()
	for {
		select {
		case <-ctx.Done():
			m.flushAll(context.Background())
			return
		case <-positions.C:
			m.mu.Lock()
			for guild, p := range m.players {
				if p.Current != nil {
					m.dirtyMu.Lock()
					m.dirtySet[guild] = true
					m.dirtyMu.Unlock()
				}
			}
			m.mu.Unlock()
		case <-tick.C:
			m.flushAll(ctx)
		}
	}
}
func (m *Music) flushAll(ctx context.Context) {
	m.dirtyMu.Lock()
	guilds := make([]string, 0, len(m.dirtySet))
	for g := range m.dirtySet {
		guilds = append(guilds, g)
	}
	m.dirtySet = map[string]bool{}
	m.dirtyMu.Unlock()
	for _, g := range guilds {
		if err := m.flush(ctx, g); err != nil {
			m.bot.app.record("warn", "Lưu hàng chờ: "+err.Error())
			m.dirty(g)
		}
	}
}

type savedSession struct {
	Voice, Text string
	Current     *Track
	Queue       []Track
	Position    int64
	Paused      bool
	Volume      int
	Loop        string
}

func (m *Music) flush(ctx context.Context, guild string) error {
	if m.bot.app.db == nil {
		return nil
	}
	m.mu.Lock()
	p := m.players[guild]
	if p == nil || (p.Current == nil && len(p.Queue) == 0) {
		m.mu.Unlock()
		_, err := m.bot.app.db.Exec(ctx, `DELETE FROM "MusicSession" WHERE "guildId"=$1`, guild)
		return err
	}
	s := savedSession{Voice: p.ChannelID, Text: p.TextID, Queue: append([]Track{}, p.Queue...), Position: p.Position, Paused: p.Paused, Volume: p.Volume, Loop: p.Loop}
	if s.Voice == "" {
		s.Voice = p.LastChannelID
	}
	if p.Current != nil {
		c := *p.Current
		s.Current = &c
	} else if p.resumeID != "" {
		s.Position = p.resumePos
	} else {
		s.Position = 0
	}
	m.mu.Unlock()
	current, err := json.Marshal(s.Current)
	if err != nil {
		return err
	}
	queue, err := json.Marshal(s.Queue)
	if err != nil {
		return err
	}
	_, err = m.bot.app.db.Exec(ctx, `INSERT INTO "MusicSession" ("guildId","voiceChannelId","textChannelId","currentTrack","queue","positionMs","paused","volume","loopMode","updatedAt") VALUES ($1,NULLIF($2,''),NULLIF($3,''),$4::jsonb,$5::jsonb,$6,$7,$8,$9,CURRENT_TIMESTAMP)
ON CONFLICT ("guildId") DO UPDATE SET "voiceChannelId"=excluded."voiceChannelId","textChannelId"=excluded."textChannelId","currentTrack"=excluded."currentTrack","queue"=excluded."queue","positionMs"=excluded."positionMs","paused"=excluded."paused","volume"=excluded."volume","loopMode"=excluded."loopMode","updatedAt"=CURRENT_TIMESTAMP`, guild, s.Voice, s.Text, string(current), string(queue), s.Position, s.Paused, s.Volume, s.Loop)
	return err
}

// forget drops the saved queue immediately (used by /leave).
func (m *Music) forget(guild string) {
	m.dirtyMu.Lock()
	delete(m.dirtySet, guild)
	m.dirtyMu.Unlock()
	if m.bot.app.db != nil {
		if _, err := m.bot.app.db.Exec(m.bot.ctx, `DELETE FROM "MusicSession" WHERE "guildId"=$1`, guild); err != nil {
			m.bot.app.record("warn", "Xóa hàng chờ đã lưu: "+err.Error())
		}
	}
}

// restore reloads queues saved before a restart. Players whose voice channel
// still has listeners rejoin and continue; others wait for /resume or /play.
func (m *Music) restore(ctx context.Context) {
	if m.bot.app.db == nil || !m.restored.CompareAndSwap(false, true) {
		return
	}
	select {
	case <-ctx.Done():
		return
	case <-time.After(5 * time.Second):
	}
	rows, err := m.bot.app.db.Query(ctx, `SELECT "guildId",COALESCE("voiceChannelId",''),COALESCE("textChannelId",''),"currentTrack","queue","positionMs","paused","volume","loopMode" FROM "MusicSession" WHERE "updatedAt" > CURRENT_TIMESTAMP - INTERVAL '24 hours'`)
	if err != nil {
		m.bot.app.record("error", "Khôi phục hàng chờ: "+err.Error())
		return
	}
	type row struct {
		guild string
		s     savedSession
	}
	var saved []row
	for rows.Next() {
		var r row
		var current, queue []byte
		if err = rows.Scan(&r.guild, &r.s.Voice, &r.s.Text, &current, &queue, &r.s.Position, &r.s.Paused, &r.s.Volume, &r.s.Loop); err != nil {
			continue
		}
		json.Unmarshal(current, &r.s.Current)
		json.Unmarshal(queue, &r.s.Queue)
		saved = append(saved, r)
	}
	rows.Close()
	m.bot.app.db.Exec(ctx, `DELETE FROM "MusicSession" WHERE "updatedAt" <= CURRENT_TIMESTAMP - INTERVAL '24 hours'`)
	for _, r := range saved {
		if !m.bot.app.guildEnabled(ctx, r.guild) {
			m.forget(r.guild)
			continue
		}
		queue := r.s.Queue
		resumeID := ""
		if r.s.Current != nil {
			if r.s.Current.ID == "" {
				r.s.Current.ID = newTrackID()
			}
			resumeID = r.s.Current.ID
			queue = append([]Track{*r.s.Current}, queue...)
		} else if len(queue) > 0 && r.s.Position > 0 {
			resumeID = queue[0].ID
		}
		for i := range queue {
			if queue[i].ID == "" {
				queue[i].ID = newTrackID()
			}
		}
		if len(queue) == 0 {
			m.forget(r.guild)
			continue
		}
		loop := r.s.Loop
		if !contains(loopModes, loop) {
			loop = "off"
		}
		m.mu.Lock()
		if m.players[r.guild] != nil {
			m.mu.Unlock()
			continue
		}
		m.players[r.guild] = &Player{GuildID: r.guild, TextID: r.s.Text, LastChannelID: r.s.Voice, Queue: queue, Volume: r.s.Volume, Loop: loop, resumeID: resumeID, resumePos: r.s.Position}
		m.mu.Unlock()
		if r.s.Voice == "" || r.s.Paused || m.humans(r.guild, r.s.Voice) == 0 {
			m.bot.app.record("info", fmt.Sprintf("Đã nạp lại hàng chờ %d bài cho %s (chờ /resume)", len(queue), r.guild))
			continue
		}
		if err = m.Resume(r.guild, r.s.Voice, r.s.Text); err != nil {
			m.bot.app.record("warn", "Khôi phục phát nhạc: "+err.Error())
			continue
		}
		m.bot.app.record("info", fmt.Sprintf("Đã khôi phục phát nhạc cho %s", r.guild))
		m.notify(r.guild, r.s.Text, fmt.Sprintf("Đã khôi phục hàng chờ (%d bài) sau khi bot khởi động lại.", len(queue)))
	}
}

func (m *Music) startHistoryLocked(p *Player, t Track) func() {
	if m.bot.app.db == nil {
		return func() {}
	}
	id := uid()
	p.historyID = id
	guild := p.GuildID
	return func() {
		_, err := m.bot.app.db.Exec(m.bot.ctx, `INSERT INTO "TrackHistory" (id,"guildId",title,author,uri,"sourceName",identifier,"lengthMs","requestedById","requestedByName","startedAt") VALUES ($1,$2,$3,$4,$5,$6,$7,$8,NULLIF($9,''),NULLIF($10,''),CURRENT_TIMESTAMP)`, id, guild, truncate(t.Info.Title, 300), truncate(t.Info.Author, 200), t.Info.URI, t.Info.SourceName, t.Info.Identifier, t.Info.Length, t.RequestedBy, truncate(t.RequestedByName, 100))
		if err != nil {
			m.bot.app.record("warn", "Lịch sử phát: "+err.Error())
		}
	}
}
func (m *Music) closeHistoryLocked(p *Player, reason string) func() {
	id := p.historyID
	p.historyID = ""
	if id == "" || m.bot.app.db == nil {
		return func() {}
	}
	played := p.Position
	if !p.trackStarted.IsZero() && played <= 0 {
		played = time.Since(p.trackStarted).Milliseconds()
	}
	return func() {
		_, err := m.bot.app.db.Exec(m.bot.ctx, `UPDATE "TrackHistory" SET "endedAt"=CURRENT_TIMESTAMP,"endReason"=$2,"playedMs"=$3 WHERE id=$1`, id, reason, played)
		if err != nil {
			m.bot.app.record("warn", "Lịch sử phát: "+err.Error())
		}
	}
}
