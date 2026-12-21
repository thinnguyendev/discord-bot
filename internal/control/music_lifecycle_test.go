package control

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
	"testing"
	"time"
)

type lavalinkCall struct {
	Method, Path string
	Body         map[string]any
}

// fakeLavalink accepts every request, records it and reports no remote track.
func fakeLavalink(t *testing.T) (*Music, func() []lavalinkCall) {
	t.Helper()
	var mu sync.Mutex
	var calls []lavalinkCall
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		var body map[string]any
		json.NewDecoder(r.Body).Decode(&body)
		mu.Lock()
		calls = append(calls, lavalinkCall{r.Method, r.URL.Path, body})
		mu.Unlock()
		if r.Method == http.MethodGet {
			fmt.Fprint(w, `{"track":null}`)
			return
		}
		w.WriteHeader(http.StatusNoContent)
	}))
	t.Cleanup(server.Close)
	bot := NewBot(&App{cfg: Config{LavaURL: server.URL}, ctx: context.Background()})
	t.Cleanup(bot.cancel)
	m := bot.music
	m.session = "session"
	m.connected.Store(true)
	return m, func() []lavalinkCall {
		mu.Lock()
		defer mu.Unlock()
		return append([]lavalinkCall{}, calls...)
	}
}

func track(id string) Track {
	t := Track{Encoded: "enc-" + id, ID: id}
	t.Info.Title = "Bài " + id
	t.Info.Length = 200000
	t.Info.IsSeekable = true
	return t
}

func playing(m *Music, current Track, queue ...Track) *Player {
	p := &Player{GuildID: "guild", ChannelID: "voice", LastChannelID: "voice", Current: &current, Queue: queue, Volume: 100, Loop: "off", Connected: true, played: true, updatedAt: time.Now()}
	m.players["guild"] = p
	return p
}

func waitFor(t *testing.T, cond func() bool) {
	t.Helper()
	deadline := time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) {
		if cond() {
			return
		}
		time.Sleep(10 * time.Millisecond)
	}
	t.Fatal("condition not reached")
}

func (m *Music) locked(f func(p *Player)) {
	m.mu.Lock()
	defer m.mu.Unlock()
	f(m.players["guild"])
}

func TestLastTrackEndClearsPlayerState(t *testing.T) {
	m, _ := fakeLavalink(t)
	p := playing(m, track("a"))
	p.Paused = true
	m.event(trackEnd("guild", "enc-a", "finished"))
	waitFor(t, func() bool {
		done := false
		m.locked(func(p *Player) { done = p.Current == nil && !p.Paused && !p.played && len(p.Queue) == 0 })
		return done
	})
	if m.PlayingTitle() != "" {
		t.Fatal("presence still reports a track after the queue ended")
	}
}

func TestReconcileFinishesLastTrackWhenEndEventIsLost(t *testing.T) {
	for name, setup := range map[string]func(p *Player){
		"near_end": func(p *Player) { p.Position = 195000 },
		"stalled":  func(p *Player) { p.Connected = false; p.updatedAt = time.Now().Add(-time.Minute) },
	} {
		t.Run(name, func(t *testing.T) {
			m, _ := fakeLavalink(t)
			setup(playing(m, track("a")))
			m.reconcileFinished(context.Background())
			m.locked(func(p *Player) {
				if p.Current != nil || len(p.Queue) != 0 {
					t.Fatalf("stale track kept: %+v", p.Current)
				}
			})
		})
	}
}

func TestLoopModesRequeueFinishedTrack(t *testing.T) {
	for mode, want := range map[string][]string{"track": {"a", "b"}, "queue": {"b", "a"}, "off": {"b"}} {
		t.Run(mode, func(t *testing.T) {
			m, _ := fakeLavalink(t)
			p := playing(m, track("a"), track("b"))
			p.Loop = mode
			if out := m.endTrack("guild", track("a"), "finished"); !out.ended {
				t.Fatal("track did not end")
			}
			got := []string{}
			m.locked(func(p *Player) {
				for _, q := range p.Queue {
					got = append(got, q.ID)
				}
			})
			if strings.Join(got, ",") != strings.Join(want, ",") {
				t.Fatalf("queue %v, want %v", got, want)
			}
		})
	}
}

func TestRepeatedFailuresHaltWithoutGhostPause(t *testing.T) {
	m, _ := fakeLavalink(t)
	p := playing(m, track("a"), track("b"))
	p.Failures = 2
	out := m.endTrack("guild", track("a"), "loadFailed")
	if !out.halted {
		t.Fatal("expected halt after three failures")
	}
	m.locked(func(p *Player) {
		if p.Current != nil || p.Paused || !p.halted || len(p.Queue) != 1 {
			t.Fatalf("unexpected state %+v", p)
		}
	})
	if err := m.Resume("guild", "", ""); err != nil {
		t.Fatal(err)
	}
	m.locked(func(p *Player) {
		if p.Current == nil || p.Current.ID != "b" || p.halted || p.Failures != 0 {
			t.Fatalf("resume did not restart the halted queue: %+v", p)
		}
	})
}

func TestSuspendKeepsQueueWithPosition(t *testing.T) {
	m, calls := fakeLavalink(t)
	p := playing(m, track("a"), track("b"))
	p.Position = 61000
	m.suspend("guild", "test")
	m.locked(func(p *Player) {
		if p.Current != nil || p.ChannelID != "" || p.LastChannelID != "voice" || len(p.Queue) != 2 || p.Queue[0].ID != "a" || p.resumeID != "a" || p.resumePos != 61000 {
			t.Fatalf("unexpected suspended state %+v", p)
		}
	})
	deleted := false
	for _, c := range calls() {
		deleted = deleted || (c.Method == http.MethodDelete && c.Path == "/v4/sessions/session/players/guild")
	}
	if !deleted {
		t.Fatal("remote player was not destroyed")
	}
	if !m.canResumeFrom("guild", "voice") || m.canResumeFrom("guild", "") {
		t.Fatal("suspended queue should be resumable from a voice channel")
	}
	// Restarting plays the kept track from its saved position.
	m.locked(func(p *Player) { p.ChannelID = "voice" })
	if err := m.next("guild"); err != nil {
		t.Fatal(err)
	}
	last := calls()[len(calls())-1]
	if last.Method != http.MethodPatch || last.Body["position"] != float64(61000) {
		t.Fatalf("did not resume from saved position: %+v", last)
	}
}

func TestStopClearsQueueAndStaysInVoice(t *testing.T) {
	m, calls := fakeLavalink(t)
	playing(m, track("a"), track("b"), track("c"))
	if err := m.Stop("guild"); err != nil {
		t.Fatal(err)
	}
	m.locked(func(p *Player) {
		if p.Current != nil || len(p.Queue) != 0 || p.ChannelID != "voice" {
			t.Fatalf("unexpected state %+v", p)
		}
	})
	last := calls()[len(calls())-1]
	if trackBody, _ := last.Body["track"].(map[string]any); last.Method != http.MethodPatch || trackBody == nil || trackBody["encoded"] != nil {
		t.Fatalf("playback was not stopped: %+v", last)
	}
	if err := m.Skip("guild", 0, false); err == nil {
		t.Fatal("skip on an empty player should explain there is nothing to skip")
	}
}

func TestSkipWithQueueLoopKeepsSkippedTrack(t *testing.T) {
	m, _ := fakeLavalink(t)
	p := playing(m, track("a"), track("b"))
	p.Loop = "queue"
	if err := m.Skip("guild", 0, false); err != nil {
		t.Fatal(err)
	}
	m.locked(func(p *Player) {
		if p.Current == nil || p.Current.ID != "b" || len(p.Queue) != 1 || p.Queue[0].ID != "a" {
			t.Fatalf("unexpected state current=%v queue=%v", p.Current, p.Queue)
		}
	})
}

func TestQueueEditingByPositionAndID(t *testing.T) {
	m, _ := fakeLavalink(t)
	playing(m, track("x"), track("a"), track("b"), track("c"), track("d"))
	ids := func() string {
		out := []string{}
		m.locked(func(p *Player) {
			for _, q := range p.Queue {
				out = append(out, q.ID)
			}
		})
		return strings.Join(out, "")
	}
	if _, err := m.Move("guild", 1, 3); err != nil || ids() != "bcad" {
		t.Fatalf("move: %v %s", err, ids())
	}
	if err := m.MoveID("guild", "d", 0); err != nil || ids() != "dbca" {
		t.Fatalf("move id: %v %s", err, ids())
	}
	if err := m.RemoveID("guild", "c"); err != nil || ids() != "dba" {
		t.Fatalf("remove id: %v %s", err, ids())
	}
	if removed, err := m.Remove("guild", 1); err != nil || removed.ID != "d" || ids() != "ba" {
		t.Fatalf("remove: %v %s", err, ids())
	}
	if _, err := m.Move("guild", 0, 1); err == nil {
		t.Fatal("invalid position accepted")
	}
	if err := m.RemoveID("guild", "missing"); err == nil {
		t.Fatal("missing id accepted")
	}
	if n, err := m.Clear("guild"); err != nil || n != 2 || ids() != "" {
		t.Fatalf("clear: %d %v", n, err)
	}
}

func TestSeekValidation(t *testing.T) {
	m, calls := fakeLavalink(t)
	stream := track("live")
	stream.Info.IsStream = true
	playing(m, stream)
	if err := m.Seek("guild", 1000); err == nil {
		t.Fatal("seek accepted on a stream")
	}
	playing(m, track("a"))
	if err := m.Seek("guild", 300000); err == nil {
		t.Fatal("seek accepted beyond track length")
	}
	if err := m.Seek("guild", 90000); err != nil {
		t.Fatal(err)
	}
	if last := calls()[len(calls())-1]; last.Body["position"] != float64(90000) {
		t.Fatalf("unexpected seek request %+v", last)
	}
	for in, want := range map[string]int64{"90": 90000, "1:30": 90000, "1:02:03": 3723000} {
		if got, err := parseTimestamp(in); err != nil || got != want {
			t.Fatalf("parseTimestamp(%q)=%d,%v", in, got, err)
		}
	}
	for _, bad := range []string{"", "1:75", "a:b", "1:2:3:4", "-5"} {
		if _, err := parseTimestamp(bad); err == nil {
			t.Fatalf("parseTimestamp(%q) accepted", bad)
		}
	}
}

func TestAuditSanitizesSecretsAndLabelsActions(t *testing.T) {
	got := sanitizeAudit(map[string]any{"currentPassword": "x", "nested": map[string]any{"token": "y", "name": "ok"}}).(map[string]any)
	if got["currentPassword"] != "***" || got["nested"].(map[string]any)["token"] != "***" || got["nested"].(map[string]any)["name"] != "ok" {
		t.Fatalf("secrets leaked: %v", got)
	}
	if auditLabel("DELETE", "/api/music/123/queue/abc") != "Xóa bài khỏi hàng chờ" || auditLabel("PUT", "/api/guilds/123") != "Cấu hình máy chủ" {
		t.Fatal("unexpected audit labels")
	}
}

func TestTrackEventsMatchReencodedTracksByQueueID(t *testing.T) {
	m, _ := fakeLavalink(t)
	current := track("a")
	withQueueID(&current)
	playing(m, current, track("b"))
	marshal := func(v any) json.RawMessage { b, _ := json.Marshal(v); return b }
	reencoded := Track{Encoded: "different-encoding", UserData: map[string]any{"qid": "a"}}
	m.event(map[string]json.RawMessage{"type": marshal("TrackEndEvent"), "guildId": marshal("guild"), "track": marshal(reencoded), "reason": marshal("finished")})
	waitFor(t, func() bool {
		ok := false
		m.locked(func(p *Player) { ok = p.Current != nil && p.Current.ID == "b" })
		return ok
	})
	other := Track{Encoded: "different-encoding", UserData: map[string]any{"qid": "zzz"}}
	if out := m.endTrack("guild", other, "finished"); out.ended {
		t.Fatal("ended the current track from an unrelated event")
	}
}
