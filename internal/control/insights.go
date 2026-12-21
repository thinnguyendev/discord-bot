package control

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"net/http"
	"regexp"
	"time"
)

func (a *App) recordUsage(guild, command, user, name string, success bool) {
	if a.db == nil || guild == "" {
		return
	}
	go func() {
		_, err := a.db.Exec(a.ctx, `INSERT INTO "CommandUsage" (id,"guildId","commandName","userId","userName",success,"createdAt") VALUES ($1,$2,$3,$4,NULLIF($5,''),$6,CURRENT_TIMESTAMP)`, uid(), guild, command, user, truncate(name, 100), success)
		if err != nil {
			a.record("warn", "Thống kê lệnh: "+err.Error())
		}
	}()
}

func statsWindow(r *http.Request) (int, string) {
	days := integer(r.URL.Query().Get("days"))
	if days != 1 && days != 7 && days != 30 && days != 90 {
		days = 7
	}
	return days, r.URL.Query().Get("guildId")
}

func (a *App) stats(w http.ResponseWriter, r *http.Request) {
	days, guild := statsWindow(r)
	ctx := r.Context()
	q := func(sql string) []map[string]any {
		items, err := a.rows(ctx, sql, days, guild)
		if err != nil {
			a.record("error", "Thống kê: "+err.Error())
			return []map[string]any{}
		}
		return items
	}
	const historyWhere = ` WHERE "startedAt" > CURRENT_TIMESTAMP - make_interval(days => $1) AND ($2='' OR "guildId"=$2)`
	const usageWhere = ` WHERE "createdAt" > CURRENT_TIMESTAMP - make_interval(days => $1) AND ($2='' OR "guildId"=$2)`
	totals := q(`SELECT row_to_json(t) FROM (SELECT (SELECT count(*) FROM "TrackHistory"` + historyWhere + `) AS tracks,
		(SELECT COALESCE(sum("playedMs"),0) FROM "TrackHistory"` + historyWhere + `) AS "playedMs",
		(SELECT count(DISTINCT "requestedById") FROM "TrackHistory"` + historyWhere + `) AS listeners,
		(SELECT count(*) FROM "CommandUsage"` + usageWhere + `) AS commands,
		(SELECT count(*) FROM "CommandUsage"` + usageWhere + ` AND NOT success) AS "failedCommands") t`)
	result := map[string]any{
		"days":          days,
		"totals":        map[string]any{},
		"topTracks":     q(`SELECT row_to_json(t) FROM (SELECT title, max(author) AS author, max(uri) AS uri, count(*) AS count FROM "TrackHistory"` + historyWhere + ` GROUP BY title ORDER BY count DESC, title LIMIT 10) t`),
		"topRequesters": q(`SELECT row_to_json(t) FROM (SELECT "requestedById" AS "userId", max(COALESCE("requestedByName","requestedById")) AS name, count(*) AS count FROM "TrackHistory"` + historyWhere + ` AND "requestedByName" IS NOT NULL GROUP BY "requestedById" ORDER BY count DESC LIMIT 10) t`),
		"topCommands":   q(`SELECT row_to_json(t) FROM (SELECT "commandName", count(*) AS count, count(*) FILTER (WHERE NOT success) AS failures FROM "CommandUsage"` + usageWhere + ` GROUP BY "commandName" ORDER BY count DESC, "commandName" LIMIT 20) t`),
		"daily": q(`SELECT row_to_json(t) FROM (SELECT d::date::text AS day,
			(SELECT count(*) FROM "TrackHistory" h WHERE ($2='' OR h."guildId"=$2) AND (h."startedAt" AT TIME ZONE 'Asia/Ho_Chi_Minh')::date = d::date) AS tracks,
			(SELECT count(*) FROM "CommandUsage" c WHERE ($2='' OR c."guildId"=$2) AND (c."createdAt" AT TIME ZONE 'Asia/Ho_Chi_Minh')::date = d::date) AS commands
			FROM generate_series((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Ho_Chi_Minh')::date - ($1 - 1), (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Ho_Chi_Minh')::date, interval '1 day') d ORDER BY d) t`),
	}
	if len(totals) > 0 {
		result["totals"] = totals[0]
	}
	jsonResponse(w, 200, result)
}

func (a *App) history(w http.ResponseWriter, r *http.Request) {
	query := r.URL.Query()
	page := integer(query.Get("page"))
	if page < 1 {
		page = 1
	}
	size := 30
	args := []any{query.Get("guildId"), "%" + query.Get("q") + "%"}
	where := ` WHERE ($1='' OR h."guildId"=$1) AND (h.title ILIKE $2 OR h.author ILIKE $2 OR COALESCE(h."requestedByName",'') ILIKE $2)`
	var total int
	if err := a.db.QueryRow(r.Context(), `SELECT count(*) FROM "TrackHistory" h`+where, args...).Scan(&total); err != nil {
		fail(w, 500, "Không thể tải lịch sử phát.")
		return
	}
	args = append(args, size, (page-1)*size)
	items, err := a.rows(r.Context(), `SELECT row_to_json(t) FROM (SELECT h.*, COALESCE(g."guildName", h."guildId") AS "guildName" FROM "TrackHistory" h LEFT JOIN "GuildConfig" g ON g."guildId"=h."guildId"`+where+` ORDER BY h."startedAt" DESC LIMIT $3 OFFSET $4) t`, args...)
	if err != nil {
		fail(w, 500, "Không thể tải lịch sử phát.")
		return
	}
	jsonResponse(w, 200, map[string]any{"items": items, "total": total, "page": page})
}

// Admin audit trail

var auditSensitive = regexp.MustCompile(`(?i)password|secret|token|cookie`)

func sanitizeAudit(v any) any {
	switch t := v.(type) {
	case map[string]any:
		out := map[string]any{}
		for k, val := range t {
			if auditSensitive.MatchString(k) {
				out[k] = "***"
			} else {
				out[k] = sanitizeAudit(val)
			}
		}
		return out
	case []any:
		if len(t) > 50 {
			t = t[:50]
		}
		out := make([]any, len(t))
		for i, val := range t {
			out[i] = sanitizeAudit(val)
		}
		return out
	case string:
		return truncate(t, 500)
	}
	return v
}

var auditPatterns = []struct {
	method string
	re     *regexp.Regexp
	label  string
}{
	{"POST", regexp.MustCompile(`^/api/login$`), "Đăng nhập"},
	{"POST", regexp.MustCompile(`^/api/logout$`), "Đăng xuất"},
	{"PUT", regexp.MustCompile(`^/api/account/password$`), "Đổi mật khẩu"},
	{"PUT", regexp.MustCompile(`^/api/guilds/[^/]+$`), "Cấu hình máy chủ"},
	{"PUT", regexp.MustCompile(`^/api/settings$`), "Cấu hình hệ thống"},
	{"PUT", regexp.MustCompile(`^/api/policies$`), "Quyền lệnh"},
	{"POST", regexp.MustCompile(`^/api/schedules$`), "Tạo lịch gửi"},
	{"PUT", regexp.MustCompile(`^/api/schedules/[^/]+$`), "Sửa lịch gửi"},
	{"DELETE", regexp.MustCompile(`^/api/schedules/[^/]+$`), "Xóa lịch gửi"},
	{"POST", regexp.MustCompile(`^/api/music/[^/]+/control$`), "Điều khiển nhạc"},
	{"POST", regexp.MustCompile(`^/api/music/[^/]+/volume$`), "Âm lượng nhạc"},
	{"POST", regexp.MustCompile(`^/api/music/[^/]+/loop$`), "Chế độ lặp"},
	{"POST", regexp.MustCompile(`^/api/music/[^/]+/seek$`), "Tua bài"},
	{"POST", regexp.MustCompile(`^/api/music/[^/]+/tracks$`), "Thêm bài"},
	{"DELETE", regexp.MustCompile(`^/api/music/[^/]+/queue/[^/]+$`), "Xóa bài khỏi hàng chờ"},
	{"POST", regexp.MustCompile(`^/api/music/[^/]+/queue/[^/]+/move$`), "Đổi vị trí bài"},
	{"POST", regexp.MustCompile(`^/api/integrations/youtube/`), "Kết nối YouTube"},
	{"DELETE", regexp.MustCompile(`^/api/integrations/youtube/`), "Kết nối YouTube"},
}

func auditLabel(method, path string) string {
	for _, p := range auditPatterns {
		if p.method == method && p.re.MatchString(path) {
			return p.label
		}
	}
	return method + " " + path
}

type statusRecorder struct {
	http.ResponseWriter
	status int
}

func (s *statusRecorder) WriteHeader(code int) {
	s.status = code
	s.ResponseWriter.WriteHeader(code)
}
func clientIP(r *http.Request) string {
	if ip := r.Header.Get("X-Real-IP"); ip != "" {
		return ip
	}
	ip, _, _ := net.SplitHostPort(r.RemoteAddr)
	return ip
}

// audit runs a mutating admin request and stores who did what with the result.
func (a *App) audit(w http.ResponseWriter, r *http.Request, adminID, adminName string, next http.Handler) {
	var detail any
	if r.Body != nil {
		raw, _ := io.ReadAll(io.LimitReader(r.Body, 64<<10))
		r.Body = io.NopCloser(bytes.NewReader(raw))
		var parsed any
		if len(raw) > 0 && json.Unmarshal(raw, &parsed) == nil {
			detail = sanitizeAudit(parsed)
		}
	}
	if r.URL.Path == "/api/login" {
		if m, ok := detail.(map[string]any); ok {
			adminName = str(m["username"])
		}
		detail = nil
	}
	rec := &statusRecorder{ResponseWriter: w, status: 200}
	next.ServeHTTP(rec, r)
	if a.db == nil {
		return
	}
	var body []byte
	if detail != nil {
		body, _ = json.Marshal(detail)
	}
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	_, err := a.db.Exec(ctx, `INSERT INTO "AdminAuditLog" (id,"adminUserId",username,method,path,action,status,detail,ip,"createdAt") VALUES ($1,NULLIF($2,''),$3,$4,$5,$6,$7,$8::jsonb,$9,CURRENT_TIMESTAMP)`, uid(), adminID, truncate(adminName, 100), r.Method, truncate(r.URL.Path, 300), auditLabel(r.Method, r.URL.Path), rec.status, nullableJSON(body), clientIP(r))
	if err != nil {
		a.record("warn", "Nhật ký quản trị: "+err.Error())
	}
}
func nullableJSON(b []byte) any {
	if len(b) == 0 {
		return nil
	}
	return string(b)
}

func (a *App) auditLogs(w http.ResponseWriter, r *http.Request, page, size int) {
	q := r.URL.Query()
	args := []any{"%" + q.Get("q") + "%"}
	where := ` WHERE (action ILIKE $1 OR username ILIKE $1 OR path ILIKE $1)`
	var total int
	if err := a.db.QueryRow(r.Context(), `SELECT count(*) FROM "AdminAuditLog"`+where, args...).Scan(&total); err != nil {
		fail(w, 500, "Không thể tải nhật ký quản trị.")
		return
	}
	args = append(args, size, (page-1)*size)
	items, err := a.rows(r.Context(), `SELECT row_to_json(t) FROM (SELECT id,username,method,path,action,status,detail,ip,"createdAt" FROM "AdminAuditLog"`+where+` ORDER BY "createdAt" DESC LIMIT $2 OFFSET $3) t`, args...)
	if err != nil {
		fail(w, 500, "Không thể tải nhật ký quản trị.")
		return
	}
	for _, item := range items {
		item["message"] = str(item["action"])
		if d, ok := item["detail"]; ok && d != nil {
			b, _ := json.Marshal(d)
			item["detail"] = truncate(string(b), 400)
		}
	}
	jsonResponse(w, 200, map[string]any{"items": items, "total": total, "page": page})
}

// maintenance purges old rows once per day according to logRetentionDays.
func (a *App) maintenance(ctx context.Context) {
	timer := time.NewTimer(time.Minute)
	defer timer.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-timer.C:
			a.purge(ctx)
			timer.Reset(24 * time.Hour)
		}
	}
}
func (a *App) purge(ctx context.Context) {
	var days int
	if err := a.db.QueryRow(ctx, `SELECT "logRetentionDays" FROM "SystemConfig" WHERE id=1`).Scan(&days); err != nil {
		a.record("warn", "Dọn log: "+err.Error())
		return
	}
	a.db.Exec(ctx, `DELETE FROM "AdminSession" WHERE "expiresAt" < CURRENT_TIMESTAMP`)
	if days <= 0 {
		return
	}
	targets := []struct{ table, column string }{{"LogRecord", "createdAt"}, {"TrackHistory", "startedAt"}, {"CommandUsage", "createdAt"}, {"AdminAuditLog", "createdAt"}}
	total := int64(0)
	for _, t := range targets {
		keep := days
		if t.table == "AdminAuditLog" && keep < 180 {
			keep = 180
		}
		for i := 0; i < 200 && ctx.Err() == nil; i++ {
			tag, err := a.db.Exec(ctx, `DELETE FROM "`+t.table+`" WHERE id IN (SELECT id FROM "`+t.table+`" WHERE "`+t.column+`" < CURRENT_TIMESTAMP - make_interval(days => $1) LIMIT 5000)`, keep)
			if err != nil {
				a.record("warn", "Dọn log "+t.table+": "+err.Error())
				break
			}
			total += tag.RowsAffected()
			if tag.RowsAffected() < 5000 {
				break
			}
		}
	}
	if total > 0 {
		a.record("info", fmt.Sprintf("Đã dọn %d bản ghi cũ hơn %d ngày", total, days))
	}
}
