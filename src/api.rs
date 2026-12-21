use super::*;
use axum::{
    Json, Router,
    body::Bytes,
    extract::{ConnectInfo, Query, State},
    http::{HeaderMap, Method, StatusCode, Uri, header},
    response::{IntoResponse, Redirect, Response},
};
use std::net::SocketAddr;

#[derive(rust_embed::RustEmbed)]
#[folder = "web/"]
struct Web;
type Params = HashMap<String, String>;
pub fn router(app: App) -> Router {
    Router::new().fallback(handle).with_state(app)
}
fn respond(code: u16, body: V) -> Response {
    (StatusCode::from_u16(code).unwrap(), Json(body)).into_response()
}
fn error(code: u16, msg: &str) -> Response {
    respond(code, json!({"error":msg}))
}
fn asset(path: &str) -> Response {
    let Some(file) = Web::get(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let cache = if path.starts_with("bundle/") {
        "public, max-age=31536000, immutable"
    } else if path == "index.html" {
        "no-store"
    } else {
        "public, max-age=3600"
    };
    (
        [
            (
                header::CONTENT_TYPE,
                mime_guess::from_path(path)
                    .first_or_octet_stream()
                    .to_string(),
            ),
            (header::CACHE_CONTROL, cache.into()),
        ],
        file.data,
    )
        .into_response()
}
fn origin_ok(h: &HeaderMap) -> bool {
    if let Some(o) = h.get("origin") {
        let Ok(u) = o.to_str().unwrap_or("").parse::<Uri>() else {
            return false;
        };
        return matches!(u.scheme_str(), Some("http" | "https"))
            && u.authority()
                .is_some_and(|a| h.get("host").is_some_and(|host| host == a.as_str()));
    }
    !h.get("sec-fetch-site").is_some_and(|s| s == "cross-site")
}
async fn handle(
    State(a): State<App>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    m: Method,
    u: Uri,
    h: HeaderMap,
    Query(q): Query<Params>,
    body: Bytes,
) -> Response {
    let path = u.path();
    let read = m == Method::GET || m == Method::HEAD;
    let mut out = if read && path.starts_with("/assets/") {
        asset(&path[8..])
    } else if read && path == "/" {
        asset("index.html")
    } else if read && path == "/api/healthz" {
        respond(
            200,
            json!({"ok":true,"mode":a.mode,"runtime":"rust","botReady":a.bot.ready()}),
        )
    } else if !read && !origin_ok(&h) {
        error(403, "Nguồn yêu cầu không hợp lệ.")
    } else if let Ok(session) = auth::session(&a, &h).await {
        if let Some(route) = path.strip_prefix("/api/") {
            let session = session.as_ref();
            let ip = h
                .get("x-real-ip")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse().ok())
                .unwrap_or(addr.ip())
                .to_string();
            if session.is_none() && !(route == "login" && m == Method::POST) {
                error(401, "Vui lòng đăng nhập.")
            } else if body.len() > 1024 * 1024 {
                error(413, "Yêu cầu quá lớn.")
            } else {
                let data = if body.is_empty() {
                    Some(V::Null)
                } else {
                    serde_json::from_slice(&body).ok()
                };
                let response = if let Some(v) = &data {
                    if matches!(
                        (m.as_str(), route),
                        ("POST", "login" | "logout") | ("PUT", "account/password")
                    ) {
                        match auth::update(
                            &a,
                            route,
                            session,
                            v,
                            &ip,
                            h.get("x-forwarded-proto").is_some_and(|v| v == "https"),
                        )
                        .await
                        {
                            Ok((code, data, cookie)) => {
                                let mut r = respond(code, data);
                                if !cookie.is_empty() {
                                    r.headers_mut()
                                        .insert(header::SET_COOKIE, cookie.parse().unwrap());
                                }
                                r
                            }
                            Err(_) => error(500, "Không thể cập nhật phiên."),
                        }
                    } else if let Some(s) = session {
                        match dispatch(&a, m.as_str(), route, s, &q, v).await {
                            Ok(v) => respond(200, v),
                            Err(e) if e.is::<sqlx::Error>() => {
                                a.log("error", "Truy vấn quản trị thất bại").await;
                                error(500, "Không thể truy vấn dữ liệu.")
                            }
                            Err(e) => error(
                                400,
                                e.downcast_ref::<Public>()
                                    .map_or("Yêu cầu hoặc tham số không hợp lệ.", |p| p.0),
                            ),
                        }
                    } else {
                        error(401, "Vui lòng đăng nhập.")
                    }
                } else {
                    error(400, "JSON không hợp lệ.")
                };
                if !read {
                    let name = session
                        .map(|s| s.name.as_str())
                        .or_else(|| data.as_ref().map(|v| text(&v["username"])))
                        .unwrap_or_default();
                    let detail = data.as_ref().map(|v| audit_detail(route, v));
                    if sqlx::query(r#"INSERT INTO "AdminAuditLog"(id,"adminUserId",username,method,path,action,status,detail,ip) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)"#)
                        .bind(uid()).bind(session.map(|s|&s.id)).bind(cut(name,100)).bind(m.as_str()).bind(cut(path,300)).bind(cut(&format!("{m} {route}"),300)).bind(response.status().as_u16() as i32).bind(detail).bind(ip).execute(&a.db).await.is_err(){a.log("warn","Không lưu được nhật ký quản trị").await;}
                }
                response
            }
        } else if read
            && matches!(
                path,
                "/login" | "/dashboard" | "/music" | "/guilds" | "/logs" | "/settings"
            )
        {
            match (session.is_some(), path == "/login") {
                (true, true) => Redirect::to("/dashboard").into_response(),
                (false, false) => Redirect::to("/login").into_response(),
                _ => asset("index.html"),
            }
        } else {
            StatusCode::NOT_FOUND.into_response()
        }
    } else {
        error(503, "Không thể kiểm tra phiên.")
    };
    let headers = out.headers_mut();
    if path.starts_with("/api/") {
        headers.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    }
    for (k, v) in [
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "same-origin"),
        (
            "content-security-policy",
            "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' https://cdn.discordapp.com https://i.ytimg.com data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'self'",
        ),
    ] {
        headers.insert(k, v.parse().unwrap());
    }
    out
}
#[derive(Debug)]
pub struct Public(pub &'static str);
impl std::fmt::Display for Public {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for Public {}
fn audit_detail(route: &str, v: &V) -> V {
    if matches!(route, "login" | "account/password") || route.starts_with("integrations/") {
        return V::Null;
    }
    let mut out = json!({});
    if let Some(routes) = v["logRoutes"].as_object() {
        for (k, val) in routes {
            if events::GROUPS.contains(&k.as_str())
                && val
                    .as_str()
                    .is_some_and(|s| id(s) || s == "off" || s.is_empty())
            {
                out["logRoutes"][k] = val.clone();
            }
        }
    }
    for k in [
        "action",
        "value",
        "mode",
        "positionMs",
        "botEnabled",
        "guildId",
        "channelId",
        "logChannelId",
        "enabled",
        "frequency",
        "musicVolume",
        "mirrorDetailedLogs",
        "logReactions",
        "emptyLeaveSeconds",
        "queuePageSize",
        "logRetentionDays",
    ] {
        if matches!(v[k], V::Number(_) | V::Bool(_)) || v[k].as_str().is_some_and(|s| s.len() < 40)
        {
            out[k] = v[k].clone()
        }
    }
    out
}
async fn rows(a: &Server, sql: &str) -> Result<V> {
    Ok(V::Array(sqlx::query_scalar(sql).fetch_all(&a.db).await?))
}
pub(crate) async fn dispatch(
    a: &App,
    m: &str,
    route: &str,
    s: &auth::Session,
    q: &Params,
    v: &V,
) -> Result<V> {
    let parts: Vec<_> = route.split('/').collect();
    let get = |k: &str| q.get(k).map(String::as_str).unwrap_or("");
    match (m,parts.as_slice()){
        ("GET",["me"])=>Ok(json!({"username":s.name})),
        ("GET",["status"])=>{
            let mut status:V=sqlx::query_scalar(r#"SELECT json_build_object('guildCount',(SELECT count(*) FROM "GuildConfig"),'logCount',(SELECT count(*) FROM "LogRecord"),'scheduleCount',(SELECT count(*) FROM "ScheduledMessage" WHERE enabled))"#).fetch_one(&a.db).await?;
            let mem=std::fs::read_to_string("/proc/self/status").unwrap_or_default().lines().find_map(|l|l.strip_prefix("VmRSS:")?.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0);
            let bot=a.bot.status().await;
            status.as_object_mut().unwrap().extend(json!({
                "runtime":"Rust","startedAt":a.started,"uptimeSeconds":(Utc::now()-a.started).num_seconds(),
                "memoryMB":mem/1024,"goroutines":tokio::runtime::Handle::current().metrics().num_alive_tasks(),
                "bot":bot,"music":music::status(a,false).await
            }).as_object().unwrap().clone());Ok(status)
        }
        ("GET",["guilds"])=>rows(a,r#"SELECT to_jsonb(g)||jsonb_build_object('logCount',(SELECT count(*) FROM "LogRecord" l WHERE l."guildId"=g."guildId")) FROM "GuildConfig" g ORDER BY "guildName""#).await,
        ("GET",["channels",g]) if id(g)=>if a.mode=="web"{Ok(json!([]))}else{a.discord("GET",&format!("/guilds/{g}/channels"),None).await},
        ("PUT",["guilds",g]) if id(g)=>save_guild(a,g,v).await,
        ("GET",["logs"]|["history"])=>page(a,route,q).await,
        ("GET",["stats"])=>{
            let days=get("days").parse::<i32>().ok().filter(|x|[1,7,30,90].contains(x)).unwrap_or(7);
            Ok(sqlx::query_scalar(include_str!("stats.sql")).bind(days).bind(get("guildId")).fetch_one(&a.db).await?)
        }
        ("GET",["settings"])=>{
            let policies=rows(a,r#"SELECT to_jsonb(p) FROM "CommandPolicy" p ORDER BY "commandName""#).await?;
            let schedules=rows(a,r#"SELECT to_jsonb(s)||jsonb_build_object('runAt',"runAt" AT TIME ZONE 'UTC','nextRunAt',"nextRunAt" AT TIME ZONE 'UTC','lastSentAt',"lastSentAt" AT TIME ZONE 'UTC') FROM "ScheduledMessage" s ORDER BY "createdAt" DESC"#).await?;
            Ok(json!({"system":a.system().await?,"policies":policies,"schedules":schedules,"commands":discord::commands().iter().map(|v|&v["name"]).collect::<Vec<_>>()}))
        }
        ("PUT",["settings"])=>{
            let owners=ids(text(&v["ownerDiscordIds"]));ensure!(!owners.is_empty()&&owners.iter().all(|x|id(x)));
            let mut fields=Vec::new();
            for key in ["idleMorningText","idleNoonText","idleEveningText","idleNightText"]{let val=text(&v[key]).trim();ensure!((1..=120).contains(&val.chars().count()));fields.push(val);}
            sqlx::query(r#"UPDATE "SystemConfig" SET "ownerDiscordIds"=$1,"queuePageSize"=$2,"idleMorningText"=$3,"idleNoonText"=$4,"idleEveningText"=$5,"idleNightText"=$6,"logRetentionDays"=COALESCE($7,"logRetentionDays"),"updatedAt"=NOW() WHERE id=1"#)
                .bind(owners.join("\n"))
                .bind(number(v,"queuePageSize",5,25)?)
                .bind(fields[0]).bind(fields[1]).bind(fields[2]).bind(fields[3])
                .bind(optional_number(v,"logRetentionDays",0,3650)?)
                .execute(&a.db).await?;
            Ok(ok())
        }
        ("PUT",["policies"])=>{
            let mut tx=a.db.begin().await?;
            for (name,val) in v.as_object().context("policies")?{
                ensure!(discord::commands().iter().any(|c|c["name"]==*name)&&matches!(text(val),"OWNER"|"EVERYONE"));
                sqlx::query(r#"UPDATE "CommandPolicy" SET "accessLevel"=$2::text::"CommandAccessLevel","updatedAt"=NOW() WHERE "commandName"=$1"#).bind(name).bind(text(val)).execute(&mut *tx).await?;
            }tx.commit().await?;Ok(ok())
        }
        ("POST",["schedules"])=>jobs::save(a,None,v).await,
        ("PUT",["schedules",key])=>jobs::save(a,Some(key),v).await,
        ("DELETE",["schedules",key])=>{sqlx::query(r#"DELETE FROM "ScheduledMessage" WHERE id=$1"#).bind(*key).execute(&a.db).await?;Ok(ok())}
        ("GET",["music"])=>Ok(music::status(a,true).await),
        (_,["music",g,rest @ ..]) if id(g)=>music::admin(a,g,m,rest,v,&s.name).await,
        (_,["integrations","youtube","oauth",rest @ ..])=>oauth::handle(a,m,rest,&s.sid).await,
        _=>anyhow::bail!(Public("Đường dẫn hoặc phương thức không hợp lệ.")),
    }
}
pub fn number(v: &V, key: &str, min: i32, max: i32) -> Result<i32> {
    v[key]
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .filter(|n| (min..=max).contains(n))
        .context("number")
}
fn optional_number(v: &V, key: &str, min: i32, max: i32) -> Result<Option<i32>> {
    v.get(key).map(|_| number(v, key, min, max)).transpose()
}
async fn save_guild(a: &App, g: &str, v: &V) -> Result<V> {
    let enabled = v["botEnabled"].as_bool().context("enabled")?;
    if let Some(routes) = v.get("logRoutes") {
        let mut validated = std::collections::HashSet::new();
        for (key, val) in routes.as_object().context("routes")? {
            ensure!(events::GROUPS.contains(&key.as_str()));
            let cid = val.as_str().context("route")?;
            if !matches!(cid, "" | "off") && validated.insert(cid) {
                ensure!(id(cid));
                a.validate_channel(g, cid, false).await?;
            }
        }
    }
    let channels = [
        "logChannelId",
        "musicChannelId",
        "welcomeChannelId",
        "voiceLobbyId",
    ];
    for k in channels {
        if let Some(val) = v.get(k) {
            let cid = val.as_str().context("channel")?;
            if !cid.is_empty() {
                ensure!(id(cid));
                a.validate_channel(g, cid, k == "voiceLobbyId").await?;
            }
        }
    }
    if let Some(t) = v.get("welcomeText") {
        ensure!(!text(t).trim().is_empty() && text(t).chars().count() <= 1500);
    }
    for k in [
        "announceNowPlaying",
        "mirrorDetailedLogs",
        "logReactions",
        "counterEnabled",
    ] {
        ensure!(v.get(k).is_none_or(V::is_boolean));
    }
    let vol = number(v, "musicVolume", 0, 200)?;
    let result=sqlx::query(r#"UPDATE "GuildConfig" SET "botEnabled"=$1,"musicVolume"=$2,
    "emptyLeaveSeconds"=COALESCE($3,"emptyLeaveSeconds"),"maxQueueLength"=COALESCE($4,"maxQueueLength"),"playlistLimit"=COALESCE($5,"playlistLimit"),
    "logChannelId"=NULLIF(COALESCE($6::jsonb->>'logChannelId',"logChannelId"),''),
    "logRoutes"=COALESCE($6->'logRoutes',"logRoutes"),
    "musicChannelId"=NULLIF(COALESCE($6->>'musicChannelId',"musicChannelId"),''),
    "voiceLobbyId"=NULLIF(COALESCE($6->>'voiceLobbyId',"voiceLobbyId"),''),
    "welcomeChannelId"=NULLIF(COALESCE($6->>'welcomeChannelId',"welcomeChannelId"),''),
    "welcomeText"=COALESCE($6->>'welcomeText',"welcomeText"),
    "announceNowPlaying"=COALESCE(($6->>'announceNowPlaying')::bool,"announceNowPlaying"),
    "mirrorDetailedLogs"=COALESCE(($6->>'mirrorDetailedLogs')::bool,"mirrorDetailedLogs"),
    "logReactions"=COALESCE(($6->>'logReactions')::bool,"logReactions"),
    "counterEnabled"=COALESCE(($6->>'counterEnabled')::bool,"counterEnabled"),"updatedAt"=NOW()
    WHERE "guildId"=$7"#)
        .bind(enabled).bind(vol).bind(optional_number(v,"emptyLeaveSeconds",0,3600)?).bind(optional_number(v,"maxQueueLength",10,2000)?).bind(optional_number(v,"playlistLimit",1,500)?).bind(v).bind(g).execute(&a.db).await?;
    ensure!(result.rows_affected() == 1);
    music::sync(a, g, enabled, vol).await?;
    Ok(ok())
}
async fn page(a: &App, route: &str, q: &Params) -> Result<V> {
    let get = |k: &str| q.get(k).map(String::as_str).unwrap_or("");
    let page = get("page").parse::<i64>().unwrap_or(1).clamp(1, 10000000);
    let skip = (page - 1) * 30;
    let search = get("q");
    if route == "logs" && get("source") == "system" {
        let logs = a.logs.lock().await;
        let filtered: Vec<_> = logs
            .iter()
            .filter(|l| {
                (get("level").is_empty() || l["level"] == get("level"))
                    && text(&l["message"])
                        .to_lowercase()
                        .contains(&search.to_lowercase())
            })
            .collect();
        return Ok(
            json!({"items":filtered.iter().skip(skip as usize).take(30).collect::<Vec<_>>(),"total":filtered.len(),"page":page}),
        );
    }
    let guild_logs = route == "logs" && get("source") != "audit";
    let query = if route == "history" {
        r#"SELECT h.*,g."guildName",h."startedAt" AS stamp FROM "TrackHistory" h LEFT JOIN "GuildConfig" g USING ("guildId") WHERE ($1='' OR h."guildId"=$1) AND $2::text IS NOT NULL AND concat_ws(' ',title,author,"requestedByName") ILIKE $3"#
    } else if get("source") == "audit" {
        r#"SELECT id,username,method,path,action,action AS message,status,detail::text AS detail,ip,"createdAt","createdAt" AS stamp FROM "AdminAuditLog" WHERE $1::text IS NOT NULL AND $2::text IS NOT NULL AND concat_ws(' ',action,username,path) ILIKE $3"#
    } else {
        r#"SELECT l.*,"createdAt" AT TIME ZONE 'UTC' AS stamp FROM "LogRecord" l
        WHERE ($1='' OR "guildId"=$1) AND ($2='' OR action=$2)
        AND ($3='%%' OR concat_ws(' ',action,message,"guildName","userId","targetId","channelId",metadata::text) ILIKE $3)
        AND ($5='' OR "userId"=$5) AND ($6='' OR "targetId"=$6)
        AND ($7='' OR "channelId"=$7 OR metadata->>'from'=$7)
        AND ($8::timestamp IS NULL OR "createdAt">=$8)
        AND ($9::timestamp IS NULL OR "createdAt"<$9)"#
    };
    let sql = format!(
        r#"WITH filtered AS NOT MATERIALIZED ({query}) SELECT json_build_object('total',(SELECT count(*) FROM filtered),'items',COALESCE((SELECT json_agg((to_jsonb(t)-'stamp')||jsonb_build_object('createdAt',stamp)) FROM (SELECT * FROM filtered ORDER BY stamp DESC,id DESC LIMIT 30 OFFSET $4) t),'[]'))"#
    );
    let mut stmt = sqlx::query_scalar(&sql)
        .bind(get("guildId"))
        .bind(get("action"))
        .bind(format!("%{search}%"))
        .bind(skip);
    if guild_logs {
        for k in ["userId", "targetId", "channelId"] {
            ensure!(
                get(k).is_empty() || id(get(k)),
                Public("ID Discord không hợp lệ.")
            );
            stmt = stmt.bind(get(k));
        }
        let boundary = |key: &str, days: i64| -> Result<Option<chrono::NaiveDateTime>> {
            if get(key).is_empty() {
                return Ok(None);
            }
            let date = chrono::NaiveDate::parse_from_str(get(key), "%Y-%m-%d")?;
            Ok(Some(
                date.and_hms_opt(0, 0, 0)
                    .context("date")?
                    .checked_add_signed(chrono::Duration::hours(days * 24 - 7))
                    .context("range")?,
            ))
        };
        let (start, end) = (boundary("from", 0)?, boundary("to", 1)?);
        ensure!(
            start.zip(end).is_none_or(|(s, e)| s < e),
            Public("Ngày kết thúc phải từ ngày bắt đầu trở đi.")
        );
        stmt = stmt.bind(start).bind(end);
    }
    let mut out: V = stmt.fetch_one(&a.db).await?;
    out["page"] = json!(page);
    if route == "logs" && !matches!(get("source"), "system" | "audit") {
        out["actions"] = json!(
            sqlx::query_scalar::<_, String>(
                r#"SELECT DISTINCT action FROM "LogRecord" ORDER BY action"#
            )
            .fetch_all(&a.db)
            .await?
        );
    }
    Ok(out)
}
