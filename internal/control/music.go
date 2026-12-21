package control

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"github.com/bwmarrin/discordgo"
	"github.com/gorilla/websocket"
	"io"
	"net/http"
	"net/url"
	"strings"
	"sync"
	"sync/atomic"
	"time"
)

type Track struct {
	Encoded string `json:"encoded"`
	Info    struct {
		Identifier string `json:"identifier"`
		SourceName string `json:"sourceName"`
		Title      string `json:"title"`
		Author     string `json:"author"`
		Length     int64  `json:"length"`
		URI        string `json:"uri"`
		Artwork    string `json:"artworkUrl"`
		IsStream   bool   `json:"isStream"`
		IsSeekable bool   `json:"isSeekable"`
	} `json:"info"`
	UserData        map[string]any `json:"userData,omitempty"`
	ID              string         `json:"id,omitempty"`
	RequestedBy     string         `json:"requestedBy,omitempty"`
	RequestedByName string         `json:"requestedByName,omitempty"`
}
type Player struct {
	GuildID                  string  `json:"guildId"`
	ChannelID                string  `json:"voiceChannelId"`
	TextID                   string  `json:"textChannelId"`
	Current                  *Track  `json:"currentTrack"`
	Queue                    []Track `json:"queue"`
	Paused                   bool    `json:"paused"`
	Volume                   int     `json:"volume"`
	Position                 int64   `json:"positionMs"`
	Connected                bool    `json:"connected"`
	Loop                     string  `json:"loop"`
	LastChannelID            string  `json:"-"`
	Failures                 int     `json:"-"`
	halted                   bool
	played                   bool
	nowMessage, nowChannel   string
	historyID                string
	trackStarted             time.Time
	updatedAt                time.Time
	resumeID                 string
	resumePos                int64
	emptyTimer, closedTimer  *time.Timer
	Session, Endpoint, Token string `json:"-"`
	voiceSync                sync.Mutex
	voiceVersion             uint64
	sentVersion              uint64
	failedEncoded            string
	joinUntil                time.Time
}
type Music struct {
	bot       *Bot
	http      *http.Client
	mu        sync.Mutex
	players   map[string]*Player
	session   string
	socket    *websocket.Conn
	connected atomic.Bool
	running   atomic.Bool
	lastError string
	version   string
	sources   []string
	plugins   []string
	closeMu   sync.Mutex
	dirtyMu   sync.Mutex
	dirtySet  map[string]bool
	restored  atomic.Bool
}

func NewMusic(b *Bot) *Music {
	return &Music{bot: b, http: &http.Client{Timeout: 20 * time.Second}, players: map[string]*Player{}, sources: []string{}, plugins: []string{}, dirtySet: map[string]bool{}}
}
func (m *Music) request(ctx context.Context, method, path string, body any, out any) error {
	var reader io.Reader
	if body != nil {
		b, e := json.Marshal(body)
		if e != nil {
			return e
		}
		reader = bytes.NewReader(b)
	}
	req, e := http.NewRequestWithContext(ctx, method, strings.TrimRight(m.bot.app.cfg.LavaURL, "/")+path, reader)
	if e != nil {
		return e
	}
	req.Header.Set("Authorization", m.bot.app.cfg.LavaPassword)
	req.Header.Set("Content-Type", "application/json")
	res, e := m.http.Do(req)
	if e != nil {
		return e
	}
	defer res.Body.Close()
	if res.StatusCode >= 300 {
		b, _ := io.ReadAll(io.LimitReader(res.Body, 2048))
		return &lavalinkHTTPError{Status: res.StatusCode, Detail: truncate(string(b), 250)}
	}
	if out != nil {
		return json.NewDecoder(io.LimitReader(res.Body, 8<<20)).Decode(out)
	}
	io.Copy(io.Discard, res.Body)
	return nil
}
func (m *Music) Run(ctx context.Context, user string) {
	if !m.running.CompareAndSwap(false, true) {
		return
	}
	defer m.running.Store(false)
	go m.reconcileLoop(ctx)
	go m.flushLoop(ctx)
	delay := time.Second
	for ctx.Err() == nil {
		u, e := url.Parse(m.bot.app.cfg.LavaURL)
		if e != nil {
			return
		}
		u.Scheme = map[string]string{"http": "ws", "https": "wss"}[u.Scheme]
		u.Path = "/v4/websocket"
		headers := http.Header{"Authorization": {m.bot.app.cfg.LavaPassword}, "User-Id": {user}, "Client-Name": {"discord-bot-go/2.0"}}
		m.mu.Lock()
		sid := m.session
		m.mu.Unlock()
		if sid != "" {
			headers.Set("Session-Id", sid)
		}
		conn, _, e := (&websocket.Dialer{HandshakeTimeout: 10 * time.Second}).DialContext(ctx, u.String(), headers)
		if e == nil {
			m.mu.Lock()
			m.socket = conn
			m.mu.Unlock()
			conn.SetReadLimit(2 << 20)
			for ctx.Err() == nil {
				_, raw, readErr := conn.ReadMessage()
				if readErr != nil {
					e = readErr
					break
				}
				var msg map[string]json.RawMessage
				if json.Unmarshal(raw, &msg) != nil {
					continue
				}
				var op string
				json.Unmarshal(msg["op"], &op)
				switch op {
				case "ready":
					var session string
					var resumed bool
					json.Unmarshal(msg["sessionId"], &session)
					json.Unmarshal(msg["resumed"], &resumed)
					m.mu.Lock()
					m.session = session
					m.lastError = ""
					if !resumed {
						for _, p := range m.players {
							p.sentVersion = 0
							p.Connected = false
						}
					}
					m.mu.Unlock()
					m.connected.Store(true)
					delay = time.Second
					m.bot.app.record("info", "Lavalink connected")
					go m.onReady(ctx, session, resumed)
				case "playerUpdate":
					var gid string
					json.Unmarshal(msg["guildId"], &gid)
					var state struct {
						Position  int64 `json:"position"`
						Connected bool  `json:"connected"`
					}
					json.Unmarshal(msg["state"], &state)
					m.mu.Lock()
					if p := m.players[gid]; p != nil {
						p.Position = state.Position
						p.Connected = state.Connected
						p.updatedAt = time.Now()
						if p.Position >= 3000 {
							p.Failures = 0
						}
						if state.Connected && p.closedTimer != nil {
							p.closedTimer.Stop()
							p.closedTimer = nil
						}
					}
					m.mu.Unlock()
				case "event":
					m.event(msg)
				}
			}
			conn.Close()
			m.mu.Lock()
			if m.socket == conn {
				m.socket = nil
			}
			m.mu.Unlock()
		}
		m.connected.Store(false)
		if m.bot.app.youtube != nil {
			m.bot.app.youtube.applied.Store(false)
		}
		if ctx.Err() != nil {
			return
		}
		m.mu.Lock()
		if e != nil {
			m.lastError = "Lavalink mất kết nối: " + truncate(e.Error(), 180)
		}
		m.mu.Unlock()
		m.bot.app.record("warn", "Lavalink disconnected; retry in "+delay.String())
		select {
		case <-ctx.Done():
			return
		case <-time.After(delay):
		}
		delay *= 2
		if delay > 15*time.Second {
			delay = 15 * time.Second
		}
	}
}

// Reconcile near-finished tracks when an end event is lost across a voice or
// WebSocket interruption. A missing remote track is required before advancing.
func (m *Music) reconcileLoop(ctx context.Context) {
	ticker := time.NewTicker(10 * time.Second)
	defer ticker.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-ticker.C:
			m.reconcileFinished(ctx)
		}
	}
}

func (m *Music) reconcileFinished(ctx context.Context) {
	type candidate struct {
		guild string
		track Track
	}
	m.mu.Lock()
	sid := m.session
	var candidates []candidate
	if m.connected.Load() && sid != "" {
		for guild, p := range m.players {
			if p.Current == nil || p.Paused || p.Current.Info.IsStream {
				continue
			}
			nearEnd := p.Current.Info.Length > 0 && p.Position > 0 && p.Position >= p.Current.Info.Length-10000
			stalled := !p.updatedAt.IsZero() && time.Since(p.updatedAt) > 45*time.Second
			if nearEnd || stalled {
				candidates = append(candidates, candidate{guild, *p.Current})
			}
		}
	}
	m.mu.Unlock()
	for _, c := range candidates {
		var remote map[string]json.RawMessage
		if err := m.request(ctx, "GET", "/v4/sessions/"+sid+"/players/"+c.guild, nil, &remote); err != nil || string(bytes.TrimSpace(remote["track"])) != "null" {
			continue
		}
		m.mu.Lock()
		same := m.session == sid
		m.mu.Unlock()
		if !same {
			continue
		}
		if outcome := m.endTrack(c.guild, c.track, "finished"); outcome.ended {
			m.bot.app.record("warn", "Khôi phục chuyển bài sau khi mất sự kiện kết thúc")
			m.advance(c.guild, outcome)
		}
	}
}
func (m *Music) onReady(ctx context.Context, sid string, resumed bool) {
	if m.bot.app.youtube != nil {
		go m.bot.app.youtube.restore(ctx)
	}
	if e := m.request(ctx, "PATCH", "/v4/sessions/"+sid, map[string]any{"resuming": true, "timeout": 60}, nil); e != nil {
		m.bot.app.record("warn", e.Error())
	}
	var info struct {
		Version struct {
			Semver string `json:"semver"`
		} `json:"version"`
		Sources []string `json:"sourceManagers"`
		Plugins []struct {
			Name    string `json:"name"`
			Version string `json:"version"`
		} `json:"plugins"`
	}
	if e := m.request(ctx, "GET", "/v4/info", nil, &info); e == nil {
		m.mu.Lock()
		m.version = info.Version.Semver
		m.sources = info.Sources
		m.plugins = []string{}
		for _, p := range info.Plugins {
			m.plugins = append(m.plugins, p.Name+" "+p.Version)
		}
		m.mu.Unlock()
	}
	go m.restore(ctx)
	if !resumed {
		m.mu.Lock()
		ids := []string{}
		for id, p := range m.players {
			if p.ChannelID != "" {
				ids = append(ids, id)
			}
		}
		m.mu.Unlock()
		for _, id := range ids {
			m.syncVoice(id)
			m.mu.Lock()
			p := m.players[id]
			var track *Track
			if p != nil {
				track = p.Current
			}
			m.mu.Unlock()
			if track != nil {
				if e := m.play(id, *track); e != nil {
					m.bot.app.record("error", e.Error())
				}
			}
		}
	}
}
func (m *Music) Close() {
	m.closeMu.Lock()
	defer m.closeMu.Unlock()
	m.mu.Lock()
	conn := m.socket
	m.mu.Unlock()
	if conn != nil {
		conn.Close()
	}
}
func (m *Music) update(guild string, payload any) error {
	m.mu.Lock()
	sid := m.session
	m.mu.Unlock()
	if !m.connected.Load() || sid == "" {
		return musicUserError("Lavalink chưa sẵn sàng, hãy thử lại sau.")
	}
	return m.request(m.bot.ctx, "PATCH", "/v4/sessions/"+sid+"/players/"+guild+"?noReplace=false", payload, nil)
}
func (m *Music) Load(query string) ([]Track, string, error) {
	query = strings.TrimSpace(query)
	searchAll := strings.HasPrefix(query, "ytsearch:") || strings.HasPrefix(query, "ytmsearch:") || strings.HasPrefix(query, "scsearch:")
	if query == "" || len(query) > 2000 {
		return nil, "", musicUserError("Từ khóa không hợp lệ.")
	}
	if !strings.HasPrefix(query, "https://") && !strings.HasPrefix(query, "http://") && !strings.HasPrefix(query, "ytsearch:") && !strings.HasPrefix(query, "ytmsearch:") && !strings.HasPrefix(query, "scsearch:") {
		query = "ytsearch:" + query
	}
	var result struct {
		LoadType string          `json:"loadType"`
		Data     json.RawMessage `json:"data"`
	}
	if e := m.request(m.bot.ctx, "GET", "/v4/loadtracks?identifier="+url.QueryEscape(query), nil, &result); e != nil {
		return nil, "", e
	}
	tracks := []Track{}
	title := ""
	switch result.LoadType {
	case "track":
		var t Track
		if e := json.Unmarshal(result.Data, &t); e != nil {
			return nil, "", e
		}
		tracks = append(tracks, t)
		title = t.Info.Title
	case "search":
		if e := json.Unmarshal(result.Data, &tracks); e != nil {
			return nil, "", e
		}
		if !strings.HasPrefix(query, "ytsearch:") && !strings.HasPrefix(query, "scsearch:") {
			break
		}
		title = "Kết quả tìm kiếm"
		if !searchAll && len(tracks) > 0 {
			tracks = tracks[:1]
			title = tracks[0].Info.Title
		}
	case "playlist":
		var p struct {
			Info struct {
				Name     string `json:"name"`
				Selected int    `json:"selectedTrack"`
			} `json:"info"`
			Tracks []Track `json:"tracks"`
		}
		if e := json.Unmarshal(result.Data, &p); e != nil {
			return nil, "", e
		}
		tracks = p.Tracks
		if p.Info.Selected > 0 && p.Info.Selected < len(tracks) {
			tracks = append(tracks[p.Info.Selected:], tracks[:p.Info.Selected]...)
		}
		title = p.Info.Name
	case "error":
		var errData struct {
			Message string `json:"message"`
		}
		json.Unmarshal(result.Data, &errData)
		return nil, "", fmt.Errorf("Không tải được nhạc: %s", errData.Message)
	}
	if len(tracks) == 0 {
		return nil, "", musicUserError("Không tìm thấy bài hát.")
	}
	if len(tracks) > m.bot.app.cfg.PlaylistMax {
		tracks = tracks[:m.bot.app.cfg.PlaylistMax]
	}
	return tracks, title, nil
}
func (m *Music) Join(guild, channel, text string) error {
	if channel == "" {
		return musicUserError("Bạn cần vào voice channel hoặc chọn kênh đích.")
	}
	if !m.connected.Load() {
		return musicUserError("Lavalink chưa sẵn sàng.")
	}
	ch, e := m.bot.session.Channel(channel)
	if e != nil || ch.GuildID != guild || (ch.Type != discordgo.ChannelTypeGuildVoice && ch.Type != discordgo.ChannelTypeGuildStageVoice) {
		return musicUserError("Voice channel không hợp lệ.")
	}
	permissions, e := m.bot.session.UserChannelPermissions(m.bot.UserID(), channel)
	if e != nil || permissions&discordgo.PermissionVoiceConnect == 0 || permissions&discordgo.PermissionVoiceSpeak == 0 {
		return musicUserError("Bot cần quyền Connect và Speak trong kênh này.")
	}
	var volume int
	m.bot.app.db.QueryRow(m.bot.ctx, `SELECT "musicVolume" FROM "GuildConfig" WHERE "guildId"=$1`, guild).Scan(&volume)
	m.mu.Lock()
	p := m.players[guild]
	if p == nil {
		p = &Player{GuildID: guild, Queue: []Track{}, Volume: volume, Loop: "off"}
		m.players[guild] = p
	}
	if p.ChannelID != "" && p.ChannelID != channel && p.Current != nil {
		m.mu.Unlock()
		return musicUserError("Bot đang phát tại một voice channel khác.")
	}
	p.TextID = text
	needs := p.ChannelID != channel || p.Session == "" || p.Endpoint == "" || p.Token == ""
	p.ChannelID = channel
	if needs {
		p.Endpoint = ""
		p.Token = ""
		p.sentVersion = 0
		p.joinUntil = time.Now().Add(15 * time.Second)
	}
	m.mu.Unlock()
	defer func() {
		m.mu.Lock()
		if p := m.players[guild]; p != nil {
			p.joinUntil = time.Time{}
		}
		m.mu.Unlock()
	}()
	if needs {
		if v, err := m.bot.session.State.VoiceState(guild, m.bot.UserID()); err == nil && v.ChannelID == channel {
			if err = m.bot.session.ChannelVoiceJoinManual(guild, "", false, true); err != nil {
				return err
			}
			select {
			case <-m.bot.ctx.Done():
				return m.bot.ctx.Err()
			case <-time.After(150 * time.Millisecond):
			}
		}
		if e = m.bot.session.ChannelVoiceJoinManual(guild, channel, false, true); e != nil {
			return e
		}
	}
	deadline := time.NewTimer(15 * time.Second)
	defer deadline.Stop()
	tick := time.NewTicker(100 * time.Millisecond)
	defer tick.Stop()
	for {
		m.mu.Lock()
		p = m.players[guild]
		complete := p != nil && p.ChannelID == channel && p.Session != "" && p.Endpoint != "" && p.Token != ""
		m.mu.Unlock()
		if complete {
			if err := m.syncVoice(guild); err != nil {
				return err
			}
			m.mu.Lock()
			p = m.players[guild]
			synced := p != nil && p.ChannelID == channel && p.Session != "" && p.Endpoint != "" && p.Token != "" && p.voiceVersion != 0 && p.sentVersion == p.voiceVersion
			if synced {
				p.LastChannelID = channel
			}
			m.mu.Unlock()
			if synced {
				m.dirty(guild)
				go m.checkEmpty(guild)
				return nil
			}
		}
		select {
		case <-m.bot.ctx.Done():
			return m.bot.ctx.Err()
		case <-deadline.C:
			return musicUserError("Discord chưa gửi đủ voice state. Kiểm tra quyền bot rồi thử /join lại.")
		case <-tick.C:
		}
	}
}
func (m *Music) VoiceServer(v *discordgo.VoiceServerUpdate) {
	m.mu.Lock()
	p := m.players[v.GuildID]
	if p != nil {
		p.Endpoint = v.Endpoint
		p.Token = v.Token
		p.voiceVersion++
	}
	m.mu.Unlock()
	if p != nil {
		go m.syncVoice(v.GuildID)
	}
}
func (m *Music) syncVoice(guild string) error {
	m.mu.Lock()
	p := m.players[guild]
	m.mu.Unlock()
	if p == nil {
		return nil
	}
	// Serialize voice updates for each player; Discord may deliver state and server
	// events concurrently while Join is waiting for both.
	p.voiceSync.Lock()
	defer p.voiceSync.Unlock()
	m.mu.Lock()
	if m.players[guild] != p || p.ChannelID == "" || p.Session == "" || p.Token == "" || p.Endpoint == "" {
		m.mu.Unlock()
		return nil
	}
	v := p.voiceVersion
	if p.sentVersion == v && v != 0 {
		m.mu.Unlock()
		return nil
	}
	voice := map[string]any{"sessionId": p.Session, "token": p.Token, "endpoint": p.Endpoint, "channelId": p.ChannelID}
	m.mu.Unlock()
	e := m.update(guild, map[string]any{"voice": voice})
	if e == nil {
		m.mu.Lock()
		if m.players[guild] == p {
			p.sentVersion = v
		}
		m.mu.Unlock()
	}
	return e
}
