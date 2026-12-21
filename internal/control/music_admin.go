package control

import (
	"net/http"
	"strings"
)

func (a *App) musicReady(w http.ResponseWriter, r *http.Request) (*Music, string, bool) {
	if a.bot == nil {
		fail(w, 503, "Bot không chạy ở chế độ này.")
		return nil, "", false
	}
	guild := r.PathValue("guild")
	if !snowflake(guild) || !a.guildEnabled(r.Context(), guild) {
		fail(w, 404, "Máy chủ không tồn tại hoặc bot đang tắt tại máy chủ này.")
		return nil, "", false
	}
	return a.bot.music, guild, true
}
func musicResult(w http.ResponseWriter, err error) {
	if err != nil {
		fail(w, 400, musicErrorMessage(err))
		return
	}
	jsonResponse(w, 200, map[string]bool{"ok": true})
}

func (a *App) musicPlayers(w http.ResponseWriter, r *http.Request) {
	if a.bot == nil {
		jsonResponse(w, 200, map[string]any{"players": []any{}, "connected": false})
		return
	}
	jsonResponse(w, 200, map[string]any{"players": a.bot.music.views(200), "connected": a.bot.music.connected.Load()})
}

func (a *App) musicControl(w http.ResponseWriter, r *http.Request) {
	m, guild, ok := a.musicReady(w, r)
	if !ok {
		return
	}
	var in struct {
		Action string `json:"action"`
	}
	if !decode(w, r, &in) {
		return
	}
	var err error
	switch in.Action {
	case "pause":
		err = m.Pause(guild, true)
	case "resume":
		err = m.Resume(guild, "", "")
	case "skip":
		err = m.Skip(guild, 0, false)
	case "stop":
		err = m.Stop(guild)
	case "leave":
		err = m.Leave(guild)
	case "shuffle":
		_, err = m.Shuffle(guild)
	case "clear":
		_, err = m.Clear(guild)
	default:
		fail(w, 400, "Thao tác không hợp lệ.")
		return
	}
	musicResult(w, err)
}
func (a *App) musicVolume(w http.ResponseWriter, r *http.Request) {
	m, guild, ok := a.musicReady(w, r)
	if !ok {
		return
	}
	var in struct {
		Value int `json:"value"`
	}
	if decode(w, r, &in) {
		musicResult(w, m.Volume(guild, in.Value))
	}
}
func (a *App) musicLoop(w http.ResponseWriter, r *http.Request) {
	m, guild, ok := a.musicReady(w, r)
	if !ok {
		return
	}
	var in struct {
		Mode string `json:"mode"`
	}
	if decode(w, r, &in) {
		musicResult(w, m.SetLoop(guild, in.Mode))
	}
}
func (a *App) musicSeek(w http.ResponseWriter, r *http.Request) {
	m, guild, ok := a.musicReady(w, r)
	if !ok {
		return
	}
	var in struct {
		PositionMs int64 `json:"positionMs"`
	}
	if decode(w, r, &in) {
		musicResult(w, m.Seek(guild, in.PositionMs))
	}
}
func (a *App) musicRemove(w http.ResponseWriter, r *http.Request) {
	m, guild, ok := a.musicReady(w, r)
	if ok {
		musicResult(w, m.RemoveID(guild, r.PathValue("id")))
	}
}
func (a *App) musicMove(w http.ResponseWriter, r *http.Request) {
	m, guild, ok := a.musicReady(w, r)
	if !ok {
		return
	}
	var in struct {
		To int `json:"to"`
	}
	if decode(w, r, &in) {
		musicResult(w, m.MoveID(guild, r.PathValue("id"), in.To))
	}
}

// musicAdd loads tracks and queues them; the bot joins voiceChannelId when it
// is not already connected.
func (a *App) musicAdd(w http.ResponseWriter, r *http.Request) {
	m, guild, ok := a.musicReady(w, r)
	if !ok {
		return
	}
	var in struct {
		Query          string `json:"query"`
		VoiceChannelID string `json:"voiceChannelId"`
	}
	if !decode(w, r, &in) {
		return
	}
	in.Query = strings.TrimSpace(in.Query)
	if in.Query == "" {
		fail(w, 400, "Nhập tên bài hát hoặc URL.")
		return
	}
	_, admin, _ := a.session(r)
	m.mu.Lock()
	voice, text := in.VoiceChannelID, ""
	if p := m.players[guild]; p != nil {
		if p.ChannelID != "" {
			voice = p.ChannelID
		} else if voice == "" {
			voice = p.LastChannelID
		}
		text = p.TextID
	}
	m.mu.Unlock()
	if voice == "" {
		fail(w, 400, "Chọn voice channel để bot tham gia.")
		return
	}
	if !snowflake(voice) {
		fail(w, 400, "Voice channel không hợp lệ.")
		return
	}
	tracks, title, err := m.Load(in.Query)
	if err != nil {
		fail(w, 400, musicErrorMessage(err))
		return
	}
	added, err := m.Enqueue(guild, voice, text, "", "Quản trị · "+admin, tracks)
	if err != nil {
		fail(w, 400, musicErrorMessage(err))
		return
	}
	jsonResponse(w, 200, map[string]any{"ok": true, "title": title, "added": added})
}
