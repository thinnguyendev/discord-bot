use super::*;
use regex::Regex;

static AUDIT: LazyLock<V> =
    LazyLock::new(|| serde_json::from_str(include_str!("audit.json")).unwrap());
static SENSITIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        "(?i)secret|token|password|authorization|trigger_metadata|keyword|url|^code$|^content$",
    )
    .unwrap()
});
static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)https?://\S*(/webhooks/|discord\.gg/|discord\.com/invite/)\S+|(?:token|password|secret|authorization)\s*[:=]\s*\S+").unwrap()
});
pub fn safe(s: &str) -> String {
    cut(&PRIVATE.replace_all(s, "[ẩn]").replace('\0', ""), 512)
}
fn value(key: &str, v: &V) -> String {
    if v.is_null() {
        return "—".into();
    }
    if SENSITIVE.is_match(key) {
        return "[ẩn]".into();
    }
    if matches!(key, "permissions" | "allow" | "deny")
        && let Ok(bits) = text(v).parse::<u64>()
    {
        let names = [
            (0, "Tạo lời mời"),
            (1, "Kick"),
            (2, "Ban"),
            (3, "Quản trị viên"),
            (4, "Quản lý kênh"),
            (5, "Quản lý máy chủ"),
            (6, "Thêm cảm xúc"),
            (7, "Xem nhật ký"),
            (8, "Ưu tiên nói"),
            (9, "Chia sẻ màn hình"),
            (10, "Xem kênh"),
            (11, "Gửi tin"),
            (12, "Gửi TTS"),
            (13, "Quản lý tin nhắn"),
            (14, "Nhúng liên kết"),
            (15, "Đính kèm"),
            (16, "Đọc lịch sử"),
            (17, "Nhắc mọi người"),
            (18, "Emoji ngoài"),
            (19, "Xem thống kê"),
            (20, "Vào voice"),
            (21, "Nói"),
            (22, "Tắt mic"),
            (23, "Tắt âm thanh"),
            (24, "Di chuyển thành viên"),
            (25, "Dùng nhận diện giọng"),
            (26, "Đổi biệt danh"),
            (27, "Quản lý biệt danh"),
            (28, "Quản lý vai trò"),
            (29, "Quản lý webhook"),
            (30, "Quản lý biểu cảm"),
            (31, "Dùng lệnh"),
            (32, "Xin phát biểu"),
            (33, "Quản lý sự kiện"),
            (34, "Quản lý luồng"),
            (35, "Tạo luồng công khai"),
            (36, "Tạo luồng riêng"),
            (37, "Nhãn dán ngoài"),
            (38, "Gửi tin trong luồng"),
            (39, "Hoạt động nhúng"),
            (40, "Hạn chế tương tác"),
            (41, "Thống kê doanh thu"),
            (42, "Soundboard"),
            (43, "Tạo biểu cảm"),
            (44, "Tạo sự kiện"),
            (45, "Âm thanh ngoài"),
            (46, "Tin thoại"),
            (48, "Đặt trạng thái voice"),
            (49, "Gửi bình chọn"),
            (50, "Ứng dụng ngoài"),
        ];
        let enabled = names
            .iter()
            .filter_map(|(i, label)| (bits & (1u64 << i) != 0).then_some(*label))
            .collect::<Vec<_>>();
        return if enabled.is_empty() {
            bits.to_string()
        } else {
            format!("{bits} · {}", enabled.join(", "))
        };
    }
    match v {
        V::String(s) => safe(s),
        V::Array(list) => cut(
            &list
                .iter()
                .take(50)
                .map(|x| value(key, x))
                .collect::<Vec<_>>()
                .join(", "),
            1600,
        ),
        V::Object(o) => [
            "id",
            "name",
            "type",
            "allow",
            "deny",
            "permission",
            "channel_id",
            "role_id",
        ]
        .iter()
        .filter_map(|k| o.get(*k).map(|v| format!("{k}={}", value(k, v))))
        .collect::<Vec<_>>()
        .join(" "),
        _ => v.to_string(),
    }
}
#[derive(Default)]
pub struct Cache {
    messages: VecDeque<(String, String)>,
    profiles: HashMap<(String, String), V>,
    channels: HashMap<String, V>,
    audit: HashMap<String, bool>,
}
#[derive(Default)]
pub struct Log {
    pub action: String,
    pub message: String,
    pub user: String,
    pub target: String,
    pub channel: String,
    pub meta: V,
}
fn diff(old: &V, new: &V, keys: &[&str]) -> V {
    V::Array(
        keys.iter()
            .filter(|&&k| old[k] != new[k] && new.get(k).is_some())
            .map(|&k| json!({"field":k,"before":value(k,&old[k]),"after":value(k,&new[k])}))
            .collect(),
    )
}
fn audit(d: &V) -> Log {
    let code = d["action_type"].as_u64().unwrap_or_default().to_string();
    let action = AUDIT[&code]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("AUDIT_{code}"));
    let changes=array(&d["changes"]).iter().map(|c|{
        let k=text(&c["key"]);
        json!({"field":safe(k),"before":value(k,&c["old_value"]),"after":value(k,&c["new_value"])})
    }).collect::<Vec<_>>();
    let target = text(&d["target_id"]).to_owned();
    let opts = &d["options"];
    let mut extra = json!({});
    for k in [
        "id",
        "type",
        "channel_id",
        "message_id",
        "count",
        "role_name",
        "members_removed",
        "delete_member_days",
        "auto_moderation_rule_name",
    ] {
        if !opts[k].is_null() {
            extra[k] = json!(value(k, &opts[k]));
        }
    }
    let channel = if action.starts_with("CHANNEL_") {
        target.clone()
    } else {
        text(&opts["channel_id"]).into()
    };
    let message = action.replace('_', " ");
    Log {
        action,
        message,
        user: text(&d["user_id"]).into(),
        target,
        channel,
        meta: json!({"auditId":d["id"],"reason":safe(text(&d["reason"])),"changes":changes,"extra":extra}),
    }
}
fn voice(old: &V, d: &V) -> Option<Log> {
    let (from, to) = (text(&old["channel_id"]), text(&d["channel_id"]));
    let changes = if from.is_empty() || to.is_empty() {
        json!([])
    } else {
        diff(
            old,
            d,
            &[
                "self_mute",
                "self_deaf",
                "mute",
                "deaf",
                "self_stream",
                "self_video",
                "suppress",
                "request_to_speak_timestamp",
            ],
        )
    };
    let (action, message) = match (from.is_empty(), to.is_empty()) {
        (true, true) => return None,
        (true, false) => ("VOICE_JOIN", "Vào kênh thoại"),
        (false, true) => ("VOICE_LEAVE", "Rời kênh thoại"),
        _ if from != to => ("VOICE_MOVE", "Chuyển kênh thoại"),
        _ if array(&changes).is_empty() => return None,
        _ => ("VOICE_STATE", "Thay đổi trạng thái thoại"),
    };
    let user = text(&d["user_id"]).to_owned();
    Some(Log {
        action: action.into(),
        message: format!("{} {message}", text(&d["member"]["user"]["username"])),
        channel: if to.is_empty() { from } else { to }.into(),
        target: user.clone(),
        user,
        meta: json!({"from":from,"to":to,"changes":changes}),
    })
}
pub const GROUPS: [&str; 6] = [
    "moderation",
    "members",
    "messages",
    "voice",
    "channels",
    "server",
];
fn group(action: &str) -> &'static str {
    match action.split('_').next().unwrap_or_default() {
        "MOD" | "AUTOMOD" | "AUTO" => "moderation",
        "MEMBER"
            if matches!(
                action,
                "MEMBER_BAN" | "MEMBER_UNBAN" | "MEMBER_KICK" | "MEMBER_PRUNE"
            ) =>
        {
            "moderation"
        }
        "MEMBER" | "BOT" | "ROLE" => "members",
        "MESSAGE" => "messages",
        "VOICE" | "STAGE" => "voice",
        "CHANNEL" | "THREAD" => "channels",
        _ => "server",
    }
}
fn destination<'a>(cfg: &'a V, action: &str) -> &'a str {
    if cfg["mirrorDetailedLogs"] == true {
        match text(&cfg["logRoutes"][group(action)]) {
            "off" => return "",
            "" => {}
            channel => return channel,
        }
    }
    text(&cfg["logChannelId"])
}
pub async fn store(a: &App, cfg: &V, mut e: Log) -> Result<()> {
    let g = text(&cfg["guildId"]);
    let dest = destination(cfg, &e.action);
    let audit = text(&e.meta["auditId"]);
    let key = if audit.is_empty() {
        uid()
    } else {
        format!("audit:{g}:{audit}")
    };
    let ts = audit
        .parse::<u64>()
        .ok()
        .and_then(|n| DateTime::from_timestamp_millis(((n >> 22) + 1420070400000) as i64))
        .unwrap_or_else(Utc::now);
    let names = a.bot.channels.read().await;
    if let Some(ch) = names.get(&e.channel) {
        e.message += &format!(" · #{ch}");
    }
    if e.action == "VOICE_MOVE"
        && let Some(ch) = names.get(text(&e.meta["from"]))
    {
        e.message += &format!(" (từ #{ch})");
    }
    drop(names);
    let changes = array(&e.meta["changes"]);
    if !changes.is_empty() {
        e.message += " · ";
        e.message += &changes
            .iter()
            .map(|c| text(&c["field"]))
            .collect::<Vec<_>>()
            .join(", ");
    }
    let inserted=sqlx::query(r#"INSERT INTO "LogRecord"(id,"guildId","guildName",action,message,"channelId","userId","targetId",metadata,"createdAt")
    VALUES ($1,$2,$3,$4,$5,NULLIF($6,''),NULLIF($7,''),NULLIF($8,''),$9,$10) ON CONFLICT(id) DO NOTHING"#)
    .bind(key).bind(g).bind(text(&cfg["guildName"])).bind(&e.action).bind(&e.message).bind(&e.channel).bind(&e.user).bind(&e.target).bind(&e.meta).bind(ts.naive_utc()).execute(&a.db).await?;
    let detailed = cfg["mirrorDetailedLogs"] == true;
    let legacy = matches!(
        e.action.as_str(),
        "VOICE_JOIN"
            | "VOICE_LEAVE"
            | "VOICE_MOVE"
            | "CHANNEL_CREATE"
            | "CHANNEL_UPDATE"
            | "CHANNEL_DELETE"
    );
    if inserted.rows_affected() == 0
        || dest.is_empty()
        || (!legacy && !detailed)
        || (e.action.starts_with("MESSAGE_") && dest == e.channel)
    {
        return Ok(());
    }
    let mut desc = e.message;
    if id(&e.user) {
        desc += &format!(" · <@{}>", e.user);
    }
    if detailed {
        if !e.target.is_empty() && e.target != e.user {
            desc += &format!("\nĐối tượng: `{}`", e.target);
        }
        if !text(&e.meta["reason"]).is_empty() {
            desc += &format!("\nLý do: {}", text(&e.meta["reason"]));
        }
        for change in changes {
            desc += &format!(
                "\n• {}: {} → {}",
                text(&change["field"]),
                text(&change["before"]),
                text(&change["after"])
            );
        }
    }
    let (app, dest) = (a.clone(), dest.to_owned());
    tokio::spawn(async move {
        if app.post(&dest,json!({"embeds":[{"title":e.action,"description":cut(&desc,1900),"timestamp":ts,"color":5991927}]})).await.is_err(){
            app.log("warn","Không gửi được log Discord").await;
        }
    });
    Ok(())
}
fn profile(v: &V) -> V {
    json!({"username":v["user"]["username"],"avatar":v["user"]["avatar"],"guildAvatar":v["avatar"],"premiumSince":v["premium_since"],"pending":v["pending"],"nick":v["nick"],"roles":v["roles"]})
}
fn channel(v: &V) -> V {
    let mut out = json!({});
    for k in [
        "name",
        "type",
        "topic",
        "nsfw",
        "parent_id",
        "position",
        "bitrate",
        "user_limit",
        "rate_limit_per_user",
        "permission_overwrites",
        "flags",
        "rtc_region",
    ] {
        out[k] = v[k].clone();
    }
    out
}
async fn init(a: &App, d: &V) -> Result<()> {
    let g = text(&d["id"]);
    let name = text(&d["name"]);
    if name.is_empty() {
        return Ok(());
    }
    sqlx::query(r#"INSERT INTO "GuildConfig"("guildId","guildName","updatedAt") VALUES($1,$2,NOW()) ON CONFLICT("guildId") DO UPDATE SET "guildName"=$2,"updatedAt"=NOW()"#).bind(g).bind(name).execute(&a.db).await?;
    a.bot.guilds.write().await.insert(g.into(), name.into());
    let mut voices = a.bot.voices.write().await;
    voices.retain(|(guild, _), _| guild != g);
    for v in array(&d["voice_states"]) {
        voices.insert((g.into(), text(&v["user_id"]).into()), v.clone());
    }
    drop(voices);
    let mut names = a.bot.channels.write().await;
    let mut cache = a.bot.cache.lock().await;
    for ch in array(&d["channels"]) {
        let cid = text(&ch["id"]);
        names.insert(cid.into(), text(&ch["name"]).into());
        cache.channels.insert(cid.into(), channel(ch));
    }
    let me = &a.bot_id;
    let mut roles = vec![g];
    for m in array(&d["members"]) {
        let u = text(&m["user"]["id"]);
        if u == me {
            roles.extend(array(&m["roles"]).iter().map(text));
        }
        cache.profiles.insert((g.into(), u.into()), profile(m));
    }
    let audit = array(&d["roles"]).iter().any(|r| {
        roles.contains(&text(&r["id"]))
            && text(&r["permissions"]).parse::<u64>().unwrap_or(0) & 136 != 0
    });
    cache.audit.insert(g.into(), audit);
    Ok(())
}
pub async fn dispatch(a: &App, kind: &str, d: &V) -> Result<()> {
    if kind == "GUILD_CREATE" {
        return init(a, d).await;
    }
    if kind == "GUILD_UPDATE" {
        let g = text(&d["id"]);
        let name = text(&d["name"]);
        a.bot.guilds.write().await.insert(g.into(), name.into());
        sqlx::query(r#"UPDATE "GuildConfig" SET "guildName"=$1 WHERE "guildId"=$2"#)
            .bind(name)
            .bind(g)
            .execute(&a.db)
            .await?;
        return Ok(());
    }
    if kind == "GUILD_DELETE" {
        a.bot.guilds.write().await.remove(text(&d["id"]));
        a.bot
            .voices
            .write()
            .await
            .retain(|(g, _), _| g != text(&d["id"]));
        a.bot
            .cache
            .lock()
            .await
            .profiles
            .retain(|(g, _), _| g != text(&d["id"]));
        return Ok(());
    }
    let g = text(&d["guild_id"]);
    if !id(g) {
        return Ok(());
    }
    if kind == "VOICE_SERVER_UPDATE" {
        return music::voice_server(a, g, d).await;
    }
    let Ok(cfg) = a.guild(g).await else {
        return Ok(());
    };
    let u = text(&d["user_id"]);
    let mid = text(&d["id"]);
    let c = text(&d["channel_id"]);
    let mut e = Log {
        action: kind.into(),
        channel: c.into(),
        user: u.into(),
        target: mid.into(),
        message: kind.replace('_', " "),
        ..Default::default()
    };
    match kind {
        "GUILD_AUDIT_LOG_ENTRY_CREATE" => {
            e = audit(d);
            let cache = a.bot.cache.lock().await;
            if let Some(profile) = cache.profiles.get(&(g.into(), e.user.clone()))
                && let Some(name) = profile["username"].as_str()
            {
                e.message += &format!(" · bởi {name}");
            }
            if let Some(profile) = cache.profiles.get(&(g.into(), e.target.clone()))
                && let Some(name) = profile["username"].as_str()
            {
                e.message += &format!(" · {name}");
            }
        }
        "VOICE_STATE_UPDATE" => {
            let key = (g.to_owned(), u.to_owned());
            let mut vs = a.bot.voices.write().await;
            let old = if c.is_empty() {
                vs.remove(&key)
            } else {
                vs.insert(key, d.clone())
            }
            .unwrap_or_default();
            drop(vs);
            if u == a.bot_id {
                return music::voice_state(a, g, d).await;
            }
            let Some(event) = voice(&old, d) else {
                return Ok(());
            };
            e = event;
            if old["channel_id"] != d["channel_id"]
                && !c.is_empty()
                && cfg["voiceLobbyId"] == c
                && d["member"]["user"]["bot"] != true
            {
                let (app, d) = (a.clone(), d.clone());
                tokio::spawn(async move {
                    if community::open_room(&app, &d).await.is_err() {
                        app.log("warn", "Không tạo được phòng thoại tạm").await;
                    }
                });
            }
        }
        "CHANNEL_CREATE" | "CHANNEL_UPDATE" | "CHANNEL_DELETE" => {
            if kind == "CHANNEL_DELETE" {
                sqlx::query(
                    r#"DELETE FROM "CommunityVoice" WHERE "guildId"=$1 AND "channelId"=$2"#,
                )
                .bind(g)
                .bind(mid)
                .execute(&a.db)
                .await?;
            }
            let mut names = a.bot.channels.write().await;
            let mut cache = a.bot.cache.lock().await;
            let new = channel(d);
            let old = if kind == "CHANNEL_DELETE" {
                names.remove(mid);
                cache.channels.remove(mid)
            } else {
                names.insert(mid.into(), text(&d["name"]).into());
                cache.channels.insert(mid.into(), new.clone())
            };
            if cache.audit.get(g) == Some(&true) {
                return Ok(());
            }
            e.channel = mid.into();
            e.message += &format!(" #{}", text(&d["name"]));
            if let Some(old) = old {
                e.meta = json!({"changes":diff(&old,&new,&new.as_object().unwrap().keys().map(String::as_str).collect::<Vec<_>>())});
            }
        }
        "GUILD_MEMBER_ADD" | "GUILD_MEMBER_REMOVE" | "GUILD_MEMBER_UPDATE" => {
            let user = text(&d["user"]["id"]);
            e.target = user.into();
            let key = (g.into(), user.into());
            let name = text(&d["user"]["username"]);
            let mut cache = a.bot.cache.lock().await;
            if kind == "GUILD_MEMBER_REMOVE" {
                cache.profiles.remove(&key);
                e.action = "MEMBER_LEAVE".into();
                e.message = format!("{name} không còn trong máy chủ");
            } else {
                let new = profile(d);
                let old = cache.profiles.insert(key, new.clone());
                if kind == "GUILD_MEMBER_ADD" {
                    drop(cache);
                    e.action = "MEMBER_JOIN".into();
                    e.message = format!("{name} tham gia máy chủ");
                    if d["user"]["bot"] != true && id(text(&cfg["welcomeChannelId"])) {
                        let msg = text(&cfg["welcomeText"])
                            .replace("{user}", &format!("<@{user}>"))
                            .replace("{server}", text(&cfg["guildName"]));
                        if a.post(text(&cfg["welcomeChannelId"]), json!({"content":msg}))
                            .await
                            .is_err()
                        {
                            a.log("warn", "Không gửi được lời chào").await;
                        }
                    }
                } else {
                    let Some(old) = old else { return Ok(()) };
                    let mut fields = vec![
                        "username",
                        "avatar",
                        "guildAvatar",
                        "premiumSince",
                        "pending",
                    ];
                    if cache.audit.get(g) != Some(&true) {
                        fields.extend(["nick", "roles"]);
                    }
                    let changes = diff(&old, &new, &fields);
                    if array(&changes).is_empty() {
                        return Ok(());
                    }
                    e.meta = json!({"changes":changes});
                    e.action = "MEMBER_PROFILE".into();
                    e.message = format!("{name} cập nhật hồ sơ");
                }
            }
        }
        "MESSAGE_CREATE" => {
            let user = text(&d["author"]["id"]);
            if d["author"]["bot"] == true
                || !id(user)
                || cfg["logChannelId"] == c
                || !d["webhook_id"].is_null()
            {
                return Ok(());
            }
            let mut cache = a.bot.cache.lock().await;
            if cache.messages.len() >= 4096 {
                cache.messages.pop_front();
            }
            cache.messages.push_back((mid.into(), user.into()));
            drop(cache);
            sqlx::query(r#"INSERT INTO "CommunityPlayer"("guildId","userId",xp,"lastXP") VALUES ($1,$2,10,NOW())
            ON CONFLICT ("guildId","userId") DO UPDATE SET xp="CommunityPlayer".xp+10,"lastXP"=NOW() WHERE "CommunityPlayer"."lastXP" IS NULL OR "CommunityPlayer"."lastXP"<=NOW()-interval '60 seconds'"#).bind(g).bind(user).execute(&a.db).await?;
            return Ok(());
        }
        "MESSAGE_UPDATE" | "MESSAGE_DELETE" => {
            if kind == "MESSAGE_UPDATE"
                && (d["edited_timestamp"].is_null() || d["author"]["bot"] == true)
            {
                return Ok(());
            }
            let cache = a.bot.cache.lock().await;
            let author = d["author"]["id"].as_str().or_else(|| {
                cache
                    .messages
                    .iter()
                    .rev()
                    .find(|(m, _)| m == mid)
                    .map(|(_, u)| u.as_str())
            });
            e.message = if kind == "MESSAGE_DELETE" {
                "Xóa tin nhắn"
            } else {
                "Chỉnh sửa tin nhắn"
            }
            .into();
            e.meta = json!({"subject":author,"editedAt":d["edited_timestamp"]});
        }
        "MESSAGE_DELETE_BULK" => {
            e.message = format!("Xóa {} tin nhắn", array(&d["ids"]).len());
            e.meta = json!({"ids":d["ids"]});
        }
        "MESSAGE_REACTION_ADD"
        | "MESSAGE_REACTION_REMOVE"
        | "MESSAGE_REACTION_REMOVE_ALL"
        | "MESSAGE_REACTION_REMOVE_EMOJI"
            if cfg["logReactions"] == true =>
        {
            e.target = text(&d["message_id"]).into();
            e.meta = json!({"emoji":d["emoji"]["name"],"emojiId":d["emoji"]["id"]});
        }
        "AUTO_MODERATION_ACTION_EXECUTION" => {
            e.target = text(&d["message_id"]).into();
            e.meta = json!({"rule":d["rule_id"],"type":d["action"]["type"]});
        }
        "GUILD_SCHEDULED_EVENT_USER_ADD" | "GUILD_SCHEDULED_EVENT_USER_REMOVE" => {
            e.target = text(&d["guild_scheduled_event_id"]).into()
        }
        "THREAD_MEMBERS_UPDATE" => {
            e.meta = json!({"members":d["member_count"],"removed":d["removed_member_ids"]})
        }
        "CHANNEL_PINS_UPDATE" | "WEBHOOKS_UPDATE" | "GUILD_INTEGRATIONS_UPDATE" => {}
        _ => return Ok(()),
    }
    store(a, &cfg, e).await
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn route_overrides_only_with_detailed_mirroring() {
        let mut cfg =
            json!({"logChannelId":"main","logRoutes":{"voice":"off","moderation":"staff"}});
        assert_eq!(destination(&cfg, "VOICE_JOIN"), "main");
        cfg["mirrorDetailedLogs"] = json!(true);
        assert_eq!(destination(&cfg, "VOICE_JOIN"), "");
        assert_eq!(destination(&cfg, "MOD_WARN"), "staff");
        assert_eq!(destination(&cfg, "MEMBER_BAN"), "staff");
        assert_eq!(destination(&cfg, "ROLE_UPDATE"), "main");
    }
    #[test]
    fn audit_is_attributed_and_redacted() {
        let e = audit(
            &json!({"action_type":14,"user_id":"7","target_id":"8","id":"9","reason":"token=hidden","changes":[{"key":"allow","old_value":"0","new_value":"8"},{"key":"code","new_value":"hidden"}]}),
        );
        assert_eq!(e.action, "CHANNEL_OVERWRITE_UPDATE");
        assert_eq!(e.user, "7");
        assert_eq!(e.channel, "8");
        assert!(!e.meta.to_string().contains("hidden"));
        assert_eq!(e.meta["changes"][0]["before"], "0");
    }
    #[test]
    fn simultaneous_voice_changes() {
        let old = json!({"channel_id":"2","self_video":false,"self_stream":false});
        assert!(voice(&old, &old).is_none());
        let e = voice(
            &old,
            &json!({"channel_id":"2","self_video":true,"self_stream":true,"session_id":"hidden"}),
        )
        .unwrap();
        assert_eq!(array(&e.meta["changes"]).len(), 2);
        assert!(!e.meta.to_string().contains("hidden"));
    }
}
