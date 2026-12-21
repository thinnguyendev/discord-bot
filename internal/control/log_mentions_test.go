package control

import (
	"encoding/json"
	"testing"
)

func TestVoiceMirrorUsesUserMentionAndChannelNames(t *testing.T) {
	const user = "448715770696826890"
	const from = "111111111111111111"
	const to = "222222222222222222"
	tests := []struct{ old, next, oldName, newName, want string }{
		{"", to, "", "Voice", "<@" + user + "> đã vào voice channel Voice."},
		{from, "", "Voice", "", "<@" + user + "> đã rời voice channel Voice."},
		{from, to, "Voice", "Phòng nhạc", "<@" + user + "> đã chuyển từ Voice sang Phòng nhạc."},
	}
	for _, tc := range tests {
		_, got := voiceLogMessage(discordUserMention(user), tc.old, tc.next, tc.oldName, tc.newName)
		if got != tc.want {
			t.Errorf("got %q, want %q", got, tc.want)
		}
	}
}

func TestLogMirrorEmbedsMentionsWithoutNotifications(t *testing.T) {
	content := "<@448715770696826890> đã vào voice channel Voice."
	payload := logMirrorPayload(content)
	data, err := json.Marshal(payload)
	if err != nil {
		t.Fatal(err)
	}
	var decoded struct {
		Content string `json:"content"`
		Embeds  []struct {
			Description string `json:"description"`
		} `json:"embeds"`
		Allowed struct {
			Parse []string `json:"parse"`
			Users []string `json:"users"`
			Roles []string `json:"roles"`
		} `json:"allowed_mentions"`
	}
	if err := json.Unmarshal(data, &decoded); err != nil {
		t.Fatal(err)
	}
	if decoded.Content != "" || len(decoded.Embeds) != 1 || decoded.Embeds[0].Description != content {
		t.Fatalf("unexpected content: %s", data)
	}
	if decoded.Allowed.Parse == nil || len(decoded.Allowed.Parse) != 0 || len(decoded.Allowed.Users) != 0 || len(decoded.Allowed.Roles) != 0 {
		t.Fatalf("notifications not disabled: %s", data)
	}
	if got := discordUserMention("1>@everyone<@2"); got != "1>@everyone<@2" {
		t.Fatalf("invalid user ID became a mention: %q", got)
	}
}
