package control

import (
	"encoding/json"
	"fmt"
	"math/rand/v2"
	"strconv"
	"strings"
	"time"

	"github.com/bwmarrin/discordgo"
)

var loopModes = []string{"off", "track", "queue"}

type guildMusicSettings struct {
	EmptyLeaveSeconds int
	MaxQueue          int
	PlaylistLimit     int
	Announce          bool
	ChannelID         string
}

func (m *Music) settings(guild string) guildMusicSettings {
	s := guildMusicSettings{MaxQueue: 500, PlaylistLimit: 100, Announce: true}
	if m.bot.app.db == nil {
		return s
	}
	var channel *string
	err := m.bot.app.db.QueryRow(m.bot.ctx, `SELECT "emptyLeaveSeconds","maxQueueLength","playlistLimit","announceNowPlaying","musicChannelId" FROM "GuildConfig" WHERE "guildId"=$1`, guild).Scan(&s.EmptyLeaveSeconds, &s.MaxQueue, &s.PlaylistLimit, &s.Announce, &channel)
	if err != nil {
		return guildMusicSettings{MaxQueue: 500, PlaylistLimit: 100, Announce: true}
	}
	if channel != nil {
		s.ChannelID = *channel
	}
	return s
}

// announceChannel returns the text channel for player notifications, or "" when disabled.
func (m *Music) announceChannel(guild, fallback string) string {
	s := m.settings(guild)
	if !s.Announce {
		return ""
	}
	if s.ChannelID != "" {
		return s.ChannelID
	}
	return fallback
}

func newTrackID() string { return uid()[:16] }

// trackKey identifies a queue item in Lavalink events. Lavalink may re-encode
// tracks, so events are matched by the queue ID echoed back in userData.
func trackKey(t Track) string {
	if id, ok := t.UserData["qid"].(string); ok && id != "" {
		return "q:" + id
	}
	if t.ID != "" {
		return "q:" + t.ID
	}
	return "e:" + t.Encoded
}

func sameTrack(current *Track, event Track) bool {
	if current == nil {
		return false
	}
	if id, ok := event.UserData["qid"].(string); ok && id != "" {
		return id == current.ID
	}
	return current.Encoded == event.Encoded || (event.Info.Identifier != "" && event.Info.Identifier == current.Info.Identifier)
}

func withQueueID(t *Track) {
	if t.ID == "" {
		t.ID = newTrackID()
	}
	data := map[string]any{"qid": t.ID}
	for k, v := range t.UserData {
		if k != "qid" {
			data[k] = v
		}
	}
	t.UserData = data
}

func (m *Music) Enqueue(guild, voice, text, user, userName string, tracks []Track) (int, error) {
	if len(tracks) == 0 {
		return 0, musicUserError("Không có bài hát.")
	}
	limits := m.settings(guild)
	if limits.PlaylistLimit > 0 && len(tracks) > limits.PlaylistLimit {
		tracks = tracks[:limits.PlaylistLimit]
	}
	m.mu.Lock()
	if p := m.players[guild]; p != nil && limits.MaxQueue > 0 {
		used := len(p.Queue)
		if p.Current != nil {
			used++
		}
		if used >= limits.MaxQueue {
			m.mu.Unlock()
			return 0, musicUserError(fmt.Sprintf("Hàng chờ đã đầy (tối đa %d bài).", limits.MaxQueue))
		}
		if used+len(tracks) > limits.MaxQueue {
			tracks = tracks[:limits.MaxQueue-used]
		}
	}
	m.mu.Unlock()
	if e := m.Join(guild, voice, text); e != nil {
		return 0, e
	}
	for i := range tracks {
		tracks[i].UserData = map[string]any{"requestedById": user}
		tracks[i].ID = newTrackID()
		tracks[i].RequestedBy = user
		tracks[i].RequestedByName = userName
		withQueueID(&tracks[i])
	}
	m.mu.Lock()
	p := m.players[guild]
	if p == nil || p.ChannelID != voice {
		m.mu.Unlock()
		return 0, musicUserError("Kết nối voice đã thay đổi. Hãy thử lại.")
	}
	p.Queue = append(p.Queue, tracks...)
	start := p.Current == nil
	if start {
		p.Failures = 0
		p.halted = false
	}
	m.mu.Unlock()
	m.dirty(guild)
	if start {
		return len(tracks), m.next(guild)
	}
	return len(tracks), nil
}

// next starts the first queued track when nothing is playing. When the queue is
// empty it finalizes the player state instead of leaving a stale "playing" view.
func (m *Music) next(guild string) error {
	m.mu.Lock()
	p := m.players[guild]
	if p == nil || p.Current != nil {
		m.mu.Unlock()
		return nil
	}
	if len(p.Queue) == 0 {
		p.Position = 0
		p.Paused = false
		m.mu.Unlock()
		m.queueFinished(guild)
		return nil
	}
	track := p.Queue[0]
	p.Queue = p.Queue[1:]
	withQueueID(&track)
	p.Current = &track
	p.Paused = false
	p.halted = false
	p.Position = 0
	if p.resumeID != "" && p.resumeID == track.ID {
		p.Position = p.resumePos
	}
	p.resumeID, p.resumePos = "", 0
	p.failedEncoded = ""
	p.updatedAt = time.Now()
	m.mu.Unlock()
	if e := m.play(guild, track); e != nil {
		m.mu.Lock()
		if p = m.players[guild]; p != nil && p.Current == &track {
			p.Queue = append([]Track{track}, p.Queue...)
			p.Current = nil
			p.Paused = false
			p.halted = true
		}
		m.mu.Unlock()
		m.dirty(guild)
		return e
	}
	m.dirty(guild)
	return nil
}
func (m *Music) play(guild string, t Track) error {
	m.mu.Lock()
	p := m.players[guild]
	if p == nil {
		m.mu.Unlock()
		return musicUserError("Player không tồn tại.")
	}
	volume := p.Volume
	paused := p.Paused
	position := p.Position
	m.mu.Unlock()
	return m.update(guild, map[string]any{"track": map[string]any{"encoded": t.Encoded, "userData": t.UserData}, "volume": volume, "paused": paused, "position": position})
}

type trackOutcome struct {
	ended, halted bool
	text          string
}

// endTrack applies a finished/failed track to the player (loop modes, failure
// counting). The caller must invoke advance with the outcome.
func (m *Music) endTrack(guild string, ended Track, reason string) trackOutcome {
	m.mu.Lock()
	p := m.players[guild]
	if p == nil || !sameTrack(p.Current, ended) {
		m.mu.Unlock()
		return trackOutcome{}
	}
	current := *p.Current
	failed := reason == "loadFailed" || p.failedEncoded == trackKey(current)
	history := m.closeHistoryLocked(p, map[bool]string{true: "failed", false: "finished"}[failed])
	p.Current = nil
	p.Position = 0
	if failed {
		p.Failures++
	} else {
		p.Failures = 0
		switch p.Loop {
		case "track":
			p.Queue = append([]Track{current}, p.Queue...)
		case "queue":
			p.Queue = append(p.Queue, current)
		}
	}
	out := trackOutcome{ended: true, text: p.TextID}
	if p.Failures >= 3 {
		p.halted = true
		out.halted = true
	}
	m.mu.Unlock()
	history()
	m.dirty(guild)
	return out
}

func (m *Music) advance(guild string, out trackOutcome) {
	if out.halted {
		m.finalizeNowPlaying(guild, "Đã dừng tự chuyển bài")
		m.notify(guild, out.text, "Đã dừng tự chuyển bài sau 3 lần phát lỗi liên tiếp. Các bài còn lại vẫn trong hàng chờ; dùng /resume để thử lại hoặc /skip để bỏ qua.")
		return
	}
	if e := m.next(guild); e != nil {
		m.bot.app.record("error", "Không thể phát bài tiếp theo: "+e.Error())
		m.notify(guild, out.text, "Không thể phát bài tiếp theo. Bài hát vẫn được giữ trong hàng chờ; dùng /resume để thử lại.")
	}
}

func (m *Music) queueFinished(guild string) {
	m.mu.Lock()
	p := m.players[guild]
	if p == nil {
		m.mu.Unlock()
		return
	}
	played := p.played
	p.played = false
	text := p.TextID
	m.mu.Unlock()
	m.finalizeNowPlaying(guild, "Đã phát xong")
	if played {
		m.notify(guild, text, "Đã phát hết hàng chờ. Dùng /play để thêm bài.")
	}
	m.bot.kickPresence()
}

// notify sends a player message to the configured music channel (or the
// command channel); it is skipped when notifications are disabled.
func (m *Music) notify(guild, fallback, content string) {
	if channel := m.announceChannel(guild, fallback); channel != "" {
		if err := m.bot.send(channel, content); err != nil {
			m.bot.app.record("warn", "Player notification: "+err.Error())
		}
	}
}

// finalizeNowPlaying removes the controls from the last "Đang phát" message.
func (m *Music) finalizeNowPlaying(guild, prefix string) {
	m.mu.Lock()
	p := m.players[guild]
	if p == nil || p.nowMessage == "" {
		m.mu.Unlock()
		return
	}
	channel, id := p.nowChannel, p.nowMessage
	p.nowChannel, p.nowMessage = "", ""
	m.mu.Unlock()
	m.editNowPlaying(channel, id, prefix)
}
func (m *Music) editNowPlaying(channel, id, prefix string) {
	if m.bot.session == nil || channel == "" || id == "" {
		return
	}
	msg, err := m.bot.session.ChannelMessage(channel, id)
	content := prefix
	if err == nil {
		title := strings.TrimPrefix(msg.Content, "Đang phát ")
		content = prefix + " " + title
	}
	empty := []discordgo.MessageComponent{}
	if _, err = m.bot.session.ChannelMessageEditComplex(&discordgo.MessageEdit{ID: id, Channel: channel, Content: &content, Components: &empty, AllowedMentions: &discordgo.MessageAllowedMentions{Parse: []discordgo.AllowedMentionType{}}}); err != nil {
		m.bot.app.record("warn", "Cập nhật tin nhắn player: "+err.Error())
	}
}

func (m *Music) trackStarted(guild string, track Track) {
	m.mu.Lock()
	p := m.players[guild]
	if p == nil || !sameTrack(p.Current, track) {
		m.mu.Unlock()
		return
	}
	current := *p.Current
	p.played = true
	p.trackStarted = time.Now()
	p.updatedAt = time.Now()
	insert := m.startHistoryLocked(p, current)
	prevChannel, prevID := p.nowChannel, p.nowMessage
	p.nowChannel, p.nowMessage = "", ""
	text := p.TextID
	m.mu.Unlock()
	insert()
	m.bot.kickPresence()
	if m.bot.session == nil {
		return
	}
	m.editNowPlaying(prevChannel, prevID, "Đã phát")
	channel := m.announceChannel(guild, text)
	if channel == "" {
		return
	}
	content := "Đang phát **" + truncate(current.Info.Title, 180) + "**"
	if current.RequestedBy != "" {
		content += " · yêu cầu bởi " + discordUserMention(current.RequestedBy)
	} else if current.RequestedByName != "" {
		content += " · " + truncate(current.RequestedByName, 60)
	}
	msg, err := m.bot.session.ChannelMessageSendComplex(channel, &discordgo.MessageSend{Content: content, Components: playerComponents(), AllowedMentions: &discordgo.MessageAllowedMentions{Parse: []discordgo.AllowedMentionType{}}})
	if err != nil {
		m.bot.app.record("error", "Player notification: "+err.Error())
		return
	}
	m.mu.Lock()
	if p = m.players[guild]; p != nil && p.Current != nil && p.Current.ID == current.ID && p.nowMessage == "" {
		p.nowChannel, p.nowMessage = channel, msg.ID
		m.mu.Unlock()
		return
	}
	m.mu.Unlock()
	m.editNowPlaying(channel, msg.ID, "Đã phát")
}

// suspend keeps the queue (current track first, with its position) after the
// bot lost its voice connection, so /resume or /play can continue later.
func (m *Music) suspend(guild, reason string) {
	m.mu.Lock()
	p := m.players[guild]
	if p == nil {
		m.mu.Unlock()
		return
	}
	history := func() {}
	if p.Current != nil {
		current := *p.Current
		if current.ID == "" {
			current.ID = newTrackID()
		}
		history = m.closeHistoryLocked(p, "disconnected")
		p.resumeID, p.resumePos = current.ID, p.Position
		p.Queue = append([]Track{current}, p.Queue...)
	}
	if p.ChannelID != "" {
		p.LastChannelID = p.ChannelID
	}
	p.Current = nil
	p.ChannelID, p.Session, p.Token, p.Endpoint = "", "", "", ""
	p.Connected, p.Paused = false, false
	p.sentVersion = 0
	p.Position = 0
	stopTimer(&p.emptyTimer)
	stopTimer(&p.closedTimer)
	waiting := len(p.Queue)
	text := p.TextID
	m.mu.Unlock()
	history()
	m.destroyRemote(guild)
	m.finalizeNowPlaying(guild, "Đã dừng")
	m.dirty(guild)
	m.bot.kickPresence()
	m.bot.app.record("warn", "Player suspended: "+reason)
	if waiting > 0 {
		m.notify(guild, text, fmt.Sprintf("Bot đã rời voice (%s). Hàng chờ %d bài được giữ lại; dùng /resume hoặc /play để phát tiếp.", reason, waiting))
	}
}
func stopTimer(t **time.Timer) {
	if *t != nil {
		(*t).Stop()
		*t = nil
	}
}
func (m *Music) destroyRemote(guild string) {
	m.mu.Lock()
	sid := m.session
	m.mu.Unlock()
	if sid != "" && m.connected.Load() {
		if e := m.request(m.bot.ctx, "DELETE", "/v4/sessions/"+sid+"/players/"+guild, nil, nil); e != nil {
			m.bot.app.record("warn", e.Error())
		}
	}
}

func (m *Music) VoiceState(v *discordgo.VoiceStateUpdate) {
	if v.UserID != m.bot.UserID() {
		go m.checkEmpty(v.GuildID)
		return
	}
	m.mu.Lock()
	p := m.players[v.GuildID]
	if p == nil {
		m.mu.Unlock()
		return
	}
	if v.ChannelID == "" {
		if time.Now().Before(p.joinUntil) {
			p.Session = ""
			m.mu.Unlock()
			return
		}
		m.mu.Unlock()
		go m.suspend(v.GuildID, "mất kết nối hoặc bị ngắt khỏi kênh")
		return
	}
	p.ChannelID = v.ChannelID
	p.LastChannelID = v.ChannelID
	p.Session = v.SessionID
	p.voiceVersion++
	m.mu.Unlock()
	go m.syncVoice(v.GuildID)
	go m.checkEmpty(v.GuildID)
	m.dirty(v.GuildID)
}

// humans counts members other than this bot in a voice channel.
func (m *Music) humans(guild, channel string) int {
	if m.bot.session == nil || m.bot.session.State == nil {
		return 0
	}
	state := m.bot.session.State
	state.RLock()
	defer state.RUnlock()
	g, err := state.Guild(guild)
	if err != nil {
		return 0
	}
	self := m.bot.UserID()
	count := 0
	for _, v := range g.VoiceStates {
		if v.ChannelID == channel && v.UserID != self && (v.Member == nil || v.Member.User == nil || !v.Member.User.Bot) {
			count++
		}
	}
	return count
}

// checkEmpty arms the optional auto-leave timer when nobody else is in the
// bot's voice channel. It is disabled unless emptyLeaveSeconds > 0.
func (m *Music) checkEmpty(guild string) {
	m.mu.Lock()
	p := m.players[guild]
	if p == nil || p.ChannelID == "" {
		m.mu.Unlock()
		return
	}
	channel := p.ChannelID
	m.mu.Unlock()
	wait := m.settings(guild).EmptyLeaveSeconds
	alone := wait > 0 && m.humans(guild, channel) == 0
	m.mu.Lock()
	defer m.mu.Unlock()
	if p = m.players[guild]; p == nil {
		return
	}
	if !alone || p.ChannelID != channel {
		stopTimer(&p.emptyTimer)
		return
	}
	if p.emptyTimer == nil {
		p.emptyTimer = time.AfterFunc(time.Duration(wait)*time.Second, func() { m.emptyExpired(guild, channel) })
	}
}
func (m *Music) emptyExpired(guild, channel string) {
	m.mu.Lock()
	p := m.players[guild]
	if p == nil || p.ChannelID != channel {
		m.mu.Unlock()
		return
	}
	p.emptyTimer = nil
	text := p.TextID
	m.mu.Unlock()
	if m.humans(guild, channel) > 0 {
		return
	}
	m.notify(guild, text, "Đã rời voice vì không còn ai trong kênh.")
	if err := m.Leave(guild); err != nil {
		m.bot.app.record("warn", "Tự rời voice: "+err.Error())
	}
}

// watchVoice recovers from a closed voice gateway: resend voice state first,
// then keep the queue and release the player if Discord does not reconnect.
func (m *Music) watchVoice(guild string, stage int) {
	m.mu.Lock()
	p := m.players[guild]
	if p == nil || p.Connected || p.ChannelID == "" {
		if p != nil {
			p.closedTimer = nil
		}
		m.mu.Unlock()
		return
	}
	if stage == 1 {
		p.sentVersion = 0
		p.closedTimer = time.AfterFunc(40*time.Second, func() { m.watchVoice(guild, 2) })
		m.mu.Unlock()
		if err := m.syncVoice(guild); err != nil {
			m.bot.app.record("warn", "Gửi lại voice state: "+err.Error())
		}
		return
	}
	p.closedTimer = nil
	m.mu.Unlock()
	m.suspend(guild, "voice không kết nối lại được")
}

func (m *Music) Leave(guild string) error {
	m.mu.Lock()
	p := m.players[guild]
	history := func() {}
	if p != nil {
		history = m.closeHistoryLocked(p, "left")
		stopTimer(&p.emptyTimer)
		stopTimer(&p.closedTimer)
	}
	m.mu.Unlock()
	history()
	m.finalizeNowPlaying(guild, "Đã dừng")
	m.mu.Lock()
	delete(m.players, guild)
	m.mu.Unlock()
	m.destroyRemote(guild)
	m.forget(guild)
	m.bot.kickPresence()
	if m.bot.session == nil {
		return nil
	}
	return m.bot.session.ChannelVoiceJoinManual(guild, "", false, true)
}

// Stop ends playback and clears the queue while staying in the voice channel.
func (m *Music) Stop(guild string) error {
	m.mu.Lock()
	p := m.players[guild]
	if p == nil {
		m.mu.Unlock()
		return musicUserError("Bot chưa vào voice.")
	}
	playing := p.Current != nil
	history := m.closeHistoryLocked(p, "stopped")
	p.Current = nil
	p.Queue = []Track{}
	p.Paused, p.halted = false, false
	p.Position = 0
	p.resumeID, p.resumePos = "", 0
	p.played = false
	m.mu.Unlock()
	history()
	m.finalizeNowPlaying(guild, "Đã dừng")
	m.dirty(guild)
	m.bot.kickPresence()
	if playing {
		return m.update(guild, map[string]any{"track": map[string]any{"encoded": nil}})
	}
	return nil
}

// Clear removes queued tracks and keeps the current track playing.
func (m *Music) Clear(guild string) (int, error) {
	m.mu.Lock()
	defer m.dirty(guild)
	defer m.mu.Unlock()
	p := m.players[guild]
	if p == nil {
		return 0, musicUserError("Chưa có hàng chờ.")
	}
	n := len(p.Queue)
	p.Queue = []Track{}
	return n, nil
}

func (m *Music) Pause(guild string, value bool) error {
	m.mu.Lock()
	p := m.players[guild]
	if p == nil || p.Current == nil {
		m.mu.Unlock()
		return musicUserError("Chưa có bài đang phát.")
	}
	m.mu.Unlock()
	if e := m.update(guild, map[string]any{"paused": value}); e != nil {
		return e
	}
	m.mu.Lock()
	if p = m.players[guild]; p != nil {
		p.Paused = value
		p.updatedAt = time.Now()
	}
	m.mu.Unlock()
	m.dirty(guild)
	m.bot.kickPresence()
	return nil
}

// canResumeFrom reports whether a user outside the bot's channel may restart a
// queue that is kept while the bot is not in voice.
func (m *Music) canResumeFrom(guild, voice string) bool {
	m.mu.Lock()
	defer m.mu.Unlock()
	p := m.players[guild]
	return voice != "" && p != nil && p.ChannelID == "" && p.Current == nil && len(p.Queue) > 0
}

// Resume unpauses the current track, or restarts a halted/suspended queue,
// joining the given voice channel (or the last one) when needed.
func (m *Music) Resume(guild, voice, text string) error {
	m.mu.Lock()
	p := m.players[guild]
	if p == nil {
		m.mu.Unlock()
		return musicUserError("Chưa có hàng chờ.")
	}
	if p.Current != nil {
		m.mu.Unlock()
		return m.Pause(guild, false)
	}
	if len(p.Queue) == 0 {
		m.mu.Unlock()
		return musicUserError("Hàng chờ trống. Dùng /play để thêm bài.")
	}
	inVoice := p.ChannelID != ""
	channel := p.ChannelID
	if channel == "" {
		channel = voice
	}
	if channel == "" {
		channel = p.LastChannelID
	}
	if text == "" {
		text = p.TextID
	}
	p.Failures, p.halted = 0, false
	m.mu.Unlock()
	if channel == "" {
		return musicUserError("Bạn cần vào voice channel để phát tiếp.")
	}
	if !inVoice {
		if err := m.Join(guild, channel, text); err != nil {
			return err
		}
	}
	return m.next(guild)
}
func (m *Music) Volume(guild string, value int) error {
	if value < 0 || value > 200 {
		return musicUserError("Âm lượng phải từ 0 đến 200.")
	}
	m.mu.Lock()
	p := m.players[guild]
	m.mu.Unlock()
	if p == nil {
		return musicUserError("Bot chưa vào voice.")
	}
	if e := m.update(guild, map[string]any{"volume": value}); e != nil {
		return e
	}
	m.mu.Lock()
	if p = m.players[guild]; p != nil {
		p.Volume = value
	}
	m.mu.Unlock()
	m.dirty(guild)
	if m.bot.app.db == nil {
		return nil
	}
	_, e := m.bot.app.db.Exec(m.bot.ctx, `UPDATE "GuildConfig" SET "musicVolume"=$2,"updatedAt"=CURRENT_TIMESTAMP WHERE "guildId"=$1`, guild, value)
	return e
}
func (m *Music) Skip(guild string, position int, all bool) error {
	m.mu.Lock()
	p := m.players[guild]
	if p == nil {
		m.mu.Unlock()
		return musicUserError("Chưa có player.")
	}
	if position > 0 && !all {
		if position > len(p.Queue) {
			m.mu.Unlock()
			return musicUserError("Vị trí queue không hợp lệ.")
		}
		p.Queue = append(p.Queue[:position-1], p.Queue[position:]...)
		m.mu.Unlock()
		m.dirty(guild)
		return nil
	}
	if all {
		p.Queue = []Track{}
	}
	if p.Current == nil {
		empty := len(p.Queue) == 0
		m.mu.Unlock()
		m.dirty(guild)
		if empty {
			if all {
				return nil
			}
			return musicUserError("Không có bài nào để bỏ qua.")
		}
		return m.next(guild)
	}
	current := *p.Current
	if p.Loop == "queue" && !all {
		p.Queue = append(p.Queue, current)
	}
	history := m.closeHistoryLocked(p, "skipped")
	p.Current = nil
	p.Position = 0
	m.mu.Unlock()
	history()
	if e := m.update(guild, map[string]any{"track": map[string]any{"encoded": nil}}); e != nil {
		return e
	}
	return m.next(guild)
}
func (m *Music) Shuffle(guild string) (int, error) {
	m.mu.Lock()
	defer m.dirty(guild)
	defer m.mu.Unlock()
	p := m.players[guild]
	if p == nil || len(p.Queue) < 2 {
		return 0, musicUserError("Cần ít nhất 2 bài trong hàng chờ để trộn.")
	}
	rand.Shuffle(len(p.Queue), func(i, j int) { p.Queue[i], p.Queue[j] = p.Queue[j], p.Queue[i] })
	return len(p.Queue), nil
}
func (m *Music) SetLoop(guild, mode string) error {
	if !contains(loopModes, mode) {
		return musicUserError("Chế độ lặp không hợp lệ.")
	}
	m.mu.Lock()
	p := m.players[guild]
	if p == nil {
		m.mu.Unlock()
		return musicUserError("Bot chưa vào voice.")
	}
	p.Loop = mode
	m.mu.Unlock()
	m.dirty(guild)
	return nil
}

// Remove deletes a queued track by 1-based position.
func (m *Music) Remove(guild string, position int) (Track, error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	p := m.players[guild]
	if p == nil || position < 1 || position > len(p.Queue) {
		return Track{}, musicUserError("Vị trí trong hàng chờ không hợp lệ.")
	}
	t := p.Queue[position-1]
	p.Queue = append(p.Queue[:position-1], p.Queue[position:]...)
	go m.dirty(guild)
	return t, nil
}

// RemoveID deletes a queued track by its queue item ID (stable across auto-advance).
func (m *Music) RemoveID(guild, id string) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	p := m.players[guild]
	if p != nil {
		for i, t := range p.Queue {
			if t.ID == id {
				p.Queue = append(p.Queue[:i], p.Queue[i+1:]...)
				go m.dirty(guild)
				return nil
			}
		}
	}
	return musicUserError("Bài hát không còn trong hàng chờ.")
}

// Move reorders the queue using 1-based positions.
func (m *Music) Move(guild string, from, to int) (Track, error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	p := m.players[guild]
	if p == nil || from < 1 || to < 1 || from > len(p.Queue) || to > len(p.Queue) {
		return Track{}, musicUserError("Vị trí trong hàng chờ không hợp lệ.")
	}
	moveTrack(p.Queue, from-1, to-1)
	go m.dirty(guild)
	return p.Queue[to-1], nil
}

// MoveID moves a queued track (by ID) to a 0-based index.
func (m *Music) MoveID(guild, id string, to int) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	p := m.players[guild]
	if p == nil {
		return musicUserError("Chưa có hàng chờ.")
	}
	for i, t := range p.Queue {
		if t.ID == id {
			if to < 0 || to >= len(p.Queue) {
				return musicUserError("Vị trí trong hàng chờ không hợp lệ.")
			}
			moveTrack(p.Queue, i, to)
			go m.dirty(guild)
			return nil
		}
	}
	return musicUserError("Bài hát không còn trong hàng chờ.")
}
func moveTrack(q []Track, from, to int) {
	t := q[from]
	if from < to {
		copy(q[from:to], q[from+1:to+1])
	} else {
		copy(q[to+1:from+1], q[to:from])
	}
	q[to] = t
}
func (m *Music) Seek(guild string, position int64) error {
	m.mu.Lock()
	p := m.players[guild]
	if p == nil || p.Current == nil {
		m.mu.Unlock()
		return musicUserError("Chưa có bài đang phát.")
	}
	info := p.Current.Info
	m.mu.Unlock()
	if info.IsStream || !info.IsSeekable {
		return musicUserError("Bài này không hỗ trợ tua.")
	}
	if position < 0 || (info.Length > 0 && position >= info.Length) {
		return musicUserError("Thời điểm tua vượt quá độ dài bài hát.")
	}
	if e := m.update(guild, map[string]any{"position": position}); e != nil {
		return e
	}
	m.mu.Lock()
	if p = m.players[guild]; p != nil {
		p.Position = position
		p.updatedAt = time.Now()
	}
	m.mu.Unlock()
	m.dirty(guild)
	return nil
}

// parseTimestamp accepts "90", "1:30" or "1:02:03".
func parseTimestamp(s string) (int64, error) {
	parts := strings.Split(strings.TrimSpace(s), ":")
	if len(parts) == 0 || len(parts) > 3 {
		return 0, musicUserError("Thời điểm không hợp lệ. Ví dụ: 1:30")
	}
	var total int64
	for i, part := range parts {
		n, err := strconv.Atoi(part)
		if err != nil || n < 0 || (i > 0 && n > 59) {
			return 0, musicUserError("Thời điểm không hợp lệ. Ví dụ: 1:30")
		}
		total = total*60 + int64(n)
	}
	return total * 1000, nil
}
func clock(ms int64) string {
	s := ms / 1000
	if s >= 3600 {
		return fmt.Sprintf("%d:%02d:%02d", s/3600, s/60%60, s%60)
	}
	return fmt.Sprintf("%d:%02d", s/60, s%60)
}
func progressBar(position, length int64) string {
	const width = 16
	n := 0
	if length > 0 {
		n = int(position * width / length)
	}
	if n > width-1 {
		n = width - 1
	}
	return "[" + strings.Repeat("━", n) + "●" + strings.Repeat("─", width-1-n) + "]"
}
func (m *Music) NowPlaying(guild string) string {
	m.mu.Lock()
	defer m.mu.Unlock()
	p := m.players[guild]
	if p == nil || p.Current == nil {
		if p != nil && len(p.Queue) > 0 {
			return fmt.Sprintf("Không có bài đang phát. Hàng chờ còn %d bài; dùng /resume để phát tiếp.", len(p.Queue))
		}
		return "Không có bài đang phát."
	}
	t := p.Current
	var out strings.Builder
	state := "Đang phát"
	if p.Paused {
		state = "Đã tạm dừng"
	}
	title := truncate(t.Info.Title, 150)
	if t.Info.URI != "" {
		title = "[" + strings.ReplaceAll(title, "]", ")") + "](" + t.Info.URI + ")"
	}
	fmt.Fprintf(&out, "**%s:** %s\n", state, title)
	if t.Info.Author != "" {
		out.WriteString(truncate(t.Info.Author, 100) + "\n")
	}
	if t.Info.IsStream {
		out.WriteString("Phát trực tiếp\n")
	} else {
		fmt.Fprintf(&out, "`%s` %s / %s\n", progressBar(p.Position, t.Info.Length), clock(p.Position), clock(t.Info.Length))
	}
	if t.RequestedBy != "" {
		out.WriteString("Yêu cầu bởi " + discordUserMention(t.RequestedBy) + "\n")
	} else if t.RequestedByName != "" {
		out.WriteString("Yêu cầu bởi " + truncate(t.RequestedByName, 60) + "\n")
	}
	fmt.Fprintf(&out, "Âm lượng %d%% · Lặp: %s · Hàng chờ %d bài", p.Volume, loopLabel(p.Loop), len(p.Queue))
	if len(p.Queue) > 0 {
		out.WriteString("\nTiếp theo: " + truncate(p.Queue[0].Info.Title, 100))
	}
	return out.String()
}
func loopLabel(mode string) string {
	switch mode {
	case "track":
		return "bài hiện tại"
	case "queue":
		return "hàng chờ"
	}
	return "tắt"
}
func (m *Music) SyncGuild(guild string, enabled bool, volume int) {
	if !enabled {
		m.Leave(guild)
		return
	}
	m.mu.Lock()
	p := m.players[guild]
	m.mu.Unlock()
	if p != nil {
		if e := m.Volume(guild, volume); e != nil {
			m.bot.app.record("error", e.Error())
		}
		go m.checkEmpty(guild)
	}
}
func (m *Music) event(msg map[string]json.RawMessage) {
	var kind, guild string
	json.Unmarshal(msg["type"], &kind)
	json.Unmarshal(msg["guildId"], &guild)
	var track Track
	json.Unmarshal(msg["track"], &track)
	m.mu.Lock()
	p := m.players[guild]
	if p == nil {
		m.mu.Unlock()
		return
	}
	text := p.TextID
	switch kind {
	case "TrackStartEvent":
		m.mu.Unlock()
		go m.trackStarted(guild, track)
		return
	case "TrackExceptionEvent":
		if !sameTrack(p.Current, track) {
			m.mu.Unlock()
			return
		}
		p.failedEncoded = trackKey(*p.Current)
		var ex struct {
			Message string `json:"message"`
			Cause   string `json:"cause"`
		}
		json.Unmarshal(msg["exception"], &ex)
		m.mu.Unlock()
		m.bot.app.record("error", "Playback "+track.Info.Identifier+": "+ex.Message+" "+truncate(ex.Cause, 300))
		go m.notify(guild, text, "Không phát được **"+truncate(track.Info.Title, 150)+"**. "+playbackFailureMessage(track, ex.Message, ex.Cause))
		return
	case "TrackEndEvent":
		var reason string
		json.Unmarshal(msg["reason"], &reason)
		m.mu.Unlock()
		if reason == "replaced" || reason == "stopped" || reason == "cleanup" {
			return
		}
		out := m.endTrack(guild, track, reason)
		if !out.ended {
			return
		}
		// Do not block the WebSocket reader while Lavalink handles the next
		// player update: it must remain able to receive track and voice events.
		go m.advance(guild, out)
		return
	case "TrackStuckEvent":
		if !sameTrack(p.Current, track) {
			m.mu.Unlock()
			return
		}
		m.mu.Unlock()
		m.bot.app.record("warn", "Track stuck: "+track.Info.Identifier)
		go m.Skip(guild, 0, false)
		return
	case "WebSocketClosedEvent":
		p.Connected = false
		var code int
		var reason string
		json.Unmarshal(msg["code"], &code)
		json.Unmarshal(msg["reason"], &reason)
		if p.closedTimer == nil && p.ChannelID != "" {
			p.closedTimer = time.AfterFunc(20*time.Second, func() { m.watchVoice(guild, 1) })
		}
		m.mu.Unlock()
		m.bot.app.record("warn", fmt.Sprintf("Voice gateway closed %d: %s", code, reason))
		return
	}
	m.mu.Unlock()
}

type playerView struct {
	GuildID          string  `json:"guildId"`
	GuildName        string  `json:"guildName"`
	VoiceChannelID   string  `json:"voiceChannelId"`
	VoiceChannelName string  `json:"voiceChannelName"`
	LastChannelID    string  `json:"lastChannelId"`
	TextChannelID    string  `json:"textChannelId"`
	CurrentTrack     *Track  `json:"currentTrack"`
	Queue            []Track `json:"queue,omitempty"`
	QueueLength      int     `json:"queueLength"`
	QueueDurationMs  int64   `json:"queueDurationMs"`
	Paused           bool    `json:"paused"`
	Halted           bool    `json:"halted"`
	Volume           int     `json:"volume"`
	PositionMs       int64   `json:"positionMs"`
	Connected        bool    `json:"connected"`
	InVoice          bool    `json:"inVoice"`
	Loop             string  `json:"loop"`
}

// views snapshots players; queue items are included up to limit (0 = none).
func (m *Music) views(limit int) []playerView {
	m.mu.Lock()
	out := []playerView{}
	for _, p := range m.players {
		v := playerView{GuildID: p.GuildID, VoiceChannelID: p.ChannelID, LastChannelID: p.LastChannelID, TextChannelID: p.TextID, QueueLength: len(p.Queue), Paused: p.Paused, Halted: p.halted, Volume: p.Volume, PositionMs: p.Position, Connected: p.Connected, InVoice: p.ChannelID != "", Loop: p.Loop}
		if v.Loop == "" {
			v.Loop = "off"
		}
		if p.Current != nil {
			c := *p.Current
			v.CurrentTrack = &c
		}
		for i, t := range p.Queue {
			v.QueueDurationMs += t.Info.Length
			if i < limit {
				v.Queue = append(v.Queue, t)
			}
		}
		if limit > 0 && v.Queue == nil {
			v.Queue = []Track{}
		}
		out = append(out, v)
	}
	m.mu.Unlock()
	for i := range out {
		if m.bot.session != nil {
			out[i].GuildName = m.bot.guildName(out[i].GuildID)
			channel := out[i].VoiceChannelID
			if channel == "" {
				channel = out[i].LastChannelID
			}
			if channel != "" {
				out[i].VoiceChannelName = m.bot.channelLabel(channel)
			}
		}
	}
	return out
}
func (m *Music) Status() map[string]any {
	sessions := m.views(0)
	queued, active := 0, 0
	for _, v := range sessions {
		queued += v.QueueLength
		if v.CurrentTrack != nil {
			active++
		}
	}
	m.mu.Lock()
	defer m.mu.Unlock()
	return map[string]any{"connected": m.connected.Load(), "nodeVersion": m.version, "sources": append([]string{}, m.sources...), "plugins": append([]string{}, m.plugins...), "lastError": m.lastError, "sessions": sessions, "queuedTracks": queued, "activeTracks": active}
}
func (m *Music) PlayingTitle() string {
	m.mu.Lock()
	defer m.mu.Unlock()
	for _, p := range m.players {
		if p.Current != nil && !p.Paused {
			return p.Current.Info.Title
		}
	}
	return ""
}
func (m *Music) Queue(guild string, page, size int) (string, int) {
	m.mu.Lock()
	defer m.mu.Unlock()
	p := m.players[guild]
	if p == nil {
		return "Hàng chờ trống.", 1
	}
	if size < 5 || size > 25 {
		size = 10
	}
	pages := (len(p.Queue) + size - 1) / size
	if pages < 1 {
		pages = 1
	}
	if page < 0 {
		page = 0
	}
	if page >= pages {
		page = pages - 1
	}
	var out strings.Builder
	if p.Current != nil {
		out.WriteString("**Đang phát:** " + truncate(p.Current.Info.Title, 150) + "\n")
	}
	var total int64
	for _, t := range p.Queue {
		total += t.Info.Length
	}
	fmt.Fprintf(&out, "**Hàng chờ · trang %d/%d** · %d bài · %s · lặp: %s\n", page+1, pages, len(p.Queue), clock(total), loopLabel(p.Loop))
	for n := page * size; n < len(p.Queue) && n < (page+1)*size; n++ {
		fmt.Fprintf(&out, "%d. %s `%s`\n", n+1, truncate(p.Queue[n].Info.Title, 65), clock(p.Queue[n].Info.Length))
	}
	if len(p.Queue) == 0 {
		out.WriteString("Không có bài tiếp theo.")
	}
	return out.String(), pages
}
