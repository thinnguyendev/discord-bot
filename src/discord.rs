use super::*;
use futures_util::StreamExt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use twilight_gateway::{Intents, Message, MessageSender, Shard, ShardId};

#[derive(Default)]
pub struct Bot {
    ready: AtomicBool,
    latency: AtomicU64,
    name: RwLock<String>,
    pub sender: std::sync::OnceLock<MessageSender>,
    pub voices: RwLock<HashMap<(String, String), V>>,
    pub guilds: RwLock<HashMap<String, String>>,
    pub channels: RwLock<HashMap<String, String>>,
    pub members: AtomicBool,
    pub cache: Mutex<events::Cache>,
    pub rooms: Mutex<()>,
    pub rest: Mutex<()>,
}
impl Bot {
    pub fn ready(&self) -> bool {
        self.ready.load(Relaxed)
    }
    pub async fn status(&self) -> V {
        json!({"enabled":self.sender.get().is_some(),"ready":self.ready(),"currentUserTag":*self.name.read().await,"guildCount":self.guilds.read().await.len(),"pingMs":self.latency.load(Relaxed),"memberEvents":self.members.load(Relaxed)})
    }
    pub fn send(&self, v: V) -> Result<()> {
        self.sender.get().context("gateway")?.send(v.to_string())?;
        Ok(())
    }
    pub async fn channel(&self, g: &str, u: &str) -> String {
        self.voices
            .read()
            .await
            .get(&(g.into(), u.into()))
            .map(|v| text(&v["channel_id"]).to_owned())
            .unwrap_or_default()
    }
}
pub fn permission(n: &str) -> u64 {
    match n {
        "timeout" | "untimeout" | "warn" | "warnings" => 1 << 40,
        "kick" => 2,
        "ban" | "unban" => 4,
        "slowmode" => 16,
        "announce" | "giveaway" | "poll" => 1 << 13,
        _ => 0,
    }
}
pub fn commands() -> &'static [V] {
    static CMDS: LazyLock<Vec<V>> = LazyLock::new(|| {
        let list: Vec<V> =
            serde_json::from_str(include_str!("../frontend/src/services/catalog.json"))
                .expect("catalog");
        list.iter().map(|row|{
            let name=text(&row[0]);
            let mut cmd=json!({"name":name,"description":row[2],"type":1,"dm_permission":false});
            let perm=permission(name);
            if perm!=0{cmd["default_member_permissions"]=json!(perm.to_string());}
            let args=row.get(3).and_then(V::as_str).unwrap_or("");
            cmd["options"]=V::Array(args.split_whitespace().map(|arg|{
                let key=arg.trim_matches(['[',']']);
                let typ=match key{"user"=>6,"channel"=>7,"all"=>5,"position"|"value"|"from"|"to"|"minutes"|"hours"|"seconds"|"sides"=>4,_=>3};
                let mut opt=json!({"type":typ,"name":key,"description":key,"required":!arg.starts_with('[')});
                if typ==4{
                    let (min,max)=match key{"minutes"=>(1,40320),"hours"=>(1,168),"seconds"=>(0,21600),"value"=>(0,200),"sides"=>(2,1000),_=>(1,2000)};
                    opt["min_value"]=json!(min);opt["max_value"]=json!(max);
                }
                if typ==7{opt["channel_types"]=json!([2,13]);}
                if key=="choice"||key=="mode"{
                    let choices=if key=="mode"{["off","track","queue"]}else{["kéo","búa","bao"]};
                    opt["choices"]=V::Array(choices.iter().map(|s|json!({"name":s,"value":s})).collect());
                }
                opt
            }).collect());cmd
        }).collect()
    });
    &CMDS
}
impl Server {
    pub async fn discord(&self, method: &str, path: &str, payload: Option<V>) -> Result<V> {
        ensure!(self.mode != "web");
        let callback = path.starts_with("/interactions/") || path.starts_with("/webhooks/");
        let _guard = if callback {
            None
        } else {
            Some(self.bot.rest.lock().await)
        };
        for _ in 0..3 {
            let mut req = self
                .http
                .request(method.parse()?, format!("{}{path}", self.discord_url));
            if !callback {
                req = req.header("Authorization", format!("Bot {}", self.discord_token));
            }
            if let Some(p) = &payload {
                req = req.json(p)
            }
            let res = req
                .send()
                .await
                .map_err(|_| api::Public("Không kết nối được Discord."))?;
            if res.status() == 429 {
                let v: V = res.json().await?;
                tokio::time::sleep(Duration::from_secs_f64(
                    v["retry_after"].as_f64().unwrap_or(1.).clamp(0.1, 60.),
                ))
                .await;
                continue;
            }
            ensure!(
                res.status().is_success(),
                api::Public("Discord từ chối thao tác. Kiểm tra quyền, vai trò và kênh.")
            );
            return Ok(if res.status() == 204 {
                V::Null
            } else {
                res.json().await?
            });
        }
        anyhow::bail!(api::Public("Discord đang giới hạn yêu cầu."))
    }
    pub async fn validate_channel(&self, g: &str, c: &str, voice: bool) -> Result<V> {
        ensure!(id(c));
        let ch = self.discord("GET", &format!("/channels/{c}"), None).await?;
        ensure!(
            ch["guild_id"] == g
                && if voice {
                    matches!(ch["type"].as_u64(), Some(2 | 13))
                } else {
                    matches!(ch["type"].as_u64(), Some(0 | 5))
                }
        );
        Ok(ch)
    }
    pub async fn post(&self, c: &str, mut v: V) -> Result<V> {
        ensure!(id(c));
        v["allowed_mentions"] = json!({"parse":[]});
        self.discord("POST", &format!("/channels/{c}/messages"), Some(v))
            .await
    }
}
pub async fn start(a: App) -> Result<()> {
    let app = a.discord("GET", "/oauth2/applications/@me", None).await?;
    ensure!(app["id"] == a.bot_id, "Application ID mismatch");
    let flags = app["flags"].as_u64().unwrap_or_default();
    let mut intents = Intents::GUILDS
        | Intents::GUILD_MODERATION
        | Intents::GUILD_EMOJIS_AND_STICKERS
        | Intents::GUILD_INTEGRATIONS
        | Intents::GUILD_WEBHOOKS
        | Intents::GUILD_INVITES
        | Intents::GUILD_VOICE_STATES
        | Intents::GUILD_MESSAGES
        | Intents::GUILD_MESSAGE_REACTIONS
        | Intents::GUILD_SCHEDULED_EVENTS
        | Intents::AUTO_MODERATION_CONFIGURATION
        | Intents::AUTO_MODERATION_EXECUTION;
    if flags & (3 << 14) != 0 {
        intents |= Intents::GUILD_MEMBERS;
        a.bot.members.store(true, Relaxed);
    } else {
        a.log(
            "warn",
            "Thiếu Server Members Intent: không thể nhận sự kiện thành viên hoặc gửi lời chào.",
        )
        .await;
    }
    let mut shard = Shard::new(ShardId::ONE, a.discord_token.clone(), intents);
    a.bot
        .sender
        .set(shard.sender())
        .map_err(|_| anyhow::anyhow!("duplicate gateway"))?;
    let scope = setting("DISCORD_COMMAND_GUILD_ID");
    ensure!(scope.is_empty() || id(&scope));
    let url = format!(
        "/applications/{}{}/commands",
        text(&app["id"]),
        if scope.is_empty() {
            String::new()
        } else {
            format!("/guilds/{scope}")
        }
    );
    a.discord("PUT", &url, Some(json!(commands()))).await?;
    tokio::spawn(music::run(a.clone()));
    let (tx, mut rx) = tokio::sync::mpsc::channel::<V>(2048);
    let worker = a.clone();
    tokio::spawn(async move {
        while let Some(v) = rx.recv().await {
            if events::dispatch(&worker, text(&v["t"]), &v["d"])
                .await
                .is_err()
            {
                worker
                    .log("warn", &format!("Không xử lý được {}", text(&v["t"])))
                    .await;
            }
        }
    });
    tokio::spawn(async move {
        while let Some(msg) = shard.next().await {
            let Ok(Message::Text(raw)) = msg else {
                a.bot.ready.store(false, Relaxed);
                continue;
            };
            let Ok(mut v) = serde_json::from_str::<V>(&raw) else {
                continue;
            };
            if v["op"] != 0 {
                continue;
            }
            if let Some(t) = shard.latency().average() {
                a.bot.latency.store(t.as_millis() as u64, Relaxed);
            }
            match text(&v["t"]) {
                "READY" | "RESUMED" => {
                    if v["t"] == "READY" {
                        *a.bot.name.write().await = text(&v["d"]["user"]["username"]).to_owned();
                    }
                    a.bot.ready.store(true, Relaxed);
                    a.log("info", "Discord đã kết nối").await
                }
                "INTERACTION_CREATE" => {
                    let a = a.clone();
                    tokio::spawn(async move {
                        if interaction(&a, &v["d"]).await.is_err() {
                            a.log("warn", "Không phản hồi được lệnh Discord").await;
                        }
                    });
                }
                _ => {
                    if v["t"] == "MESSAGE_CREATE" || v["t"] == "MESSAGE_UPDATE" {
                        v["d"]["content"] = V::Null;
                        v["d"]["attachments"] = V::Null;
                        v["d"]["embeds"] = V::Null;
                    }
                    if tx.send(v).await.is_err() {
                        break;
                    }
                }
            }
        }
        a.bot.ready.store(false, Relaxed);
    });
    Ok(())
}
fn permitted(bits: u64, name: &str) -> bool {
    let p = permission(name);
    p == 0 || bits & 8 != 0 || bits & p == p
}
pub(crate) async fn interaction(a: &App, d: &V) -> Result<()> {
    let (g, u) = (text(&d["guild_id"]), text(&d["member"]["user"]["id"]));
    let data = &d["data"];
    let custom = text(&data["custom_id"]);
    let name = if custom.starts_with("draw:") {
        "giveaway"
    } else if custom.starts_with("page:") {
        "queue"
    } else if custom.starts_with("pick:") {
        "search"
    } else if let Some(n) = custom.strip_prefix("music:") {
        n
    } else {
        text(&data["name"])
    };
    let join = custom.starts_with("draw:");
    let allowed = id(g)
        && id(u)
        && commands().iter().any(|v| v["name"] == name)
        && (join || permitted(text(&d["member"]["permissions"]).parse().unwrap_or(0), name));
    let private = !allowed || !custom.is_empty() || permission(name) != 0 || name == "search";
    let token = text(&d["token"]);
    let callback = format!("/interactions/{}/{token}/callback", text(&d["id"]));
    a.discord(
        "POST",
        &callback,
        Some(json!({"type":5,"data":{"flags":if private{64}else{0}}})),
    )
    .await?;
    let mut opts = json!({});
    for o in array(&data["options"]) {
        opts[text(&o["name"])] = o["value"].clone();
    }
    let result:Result<V>=async{
        ensure!(allowed,api::Public("Bạn không có quyền thực hiện lệnh này."));
        let cfg=a.guild(g).await.map_err(|_|api::Public("Bot chưa bật tại máy chủ này."))?;
        if !join{
            let access:String=sqlx::query_scalar(r#"SELECT "accessLevel"::text FROM "CommandPolicy" WHERE "commandName"=$1"#).bind(name).fetch_one(&a.db).await?;
            ensure!(access=="EVERYONE"||(access=="OWNER"&&ids(text(&a.system().await?["ownerDiscordIds"])).contains(&u)),api::Public("Lệnh dành cho chủ bot."));
        }
        match name{
            "help"=>Ok(json!({"content":commands().iter().map(|v|format!("`/{}` {}",text(&v["name"]),text(&v["description"]))).collect::<Vec<_>>().join("\n")})),
            "ping"=>Ok(json!({"content":format!("Gateway {} ms · Lavalink {}",a.bot.latency.load(Relaxed),a.music.connected())})),
            _ if community::handles(name)=>community::command(a,d,&cfg,name,&opts).await,
            _=>music::command(a,d,&cfg,name,&opts).await,
        }
    }.await;
    let user = text(&d["member"]["user"]["username"]);
    if id(g) && id(u) {
        let _=sqlx::query(r#"INSERT INTO "CommandUsage"(id,"guildId","commandName","userId","userName",success) VALUES($1,$2,$3,$4,$5,$6)"#).bind(uid()).bind(g).bind(if join{"giveaway_join"}else{name}).bind(u).bind(user).bind(result.is_ok()).execute(&a.db).await;
    }
    let mut response=result.unwrap_or_else(|err|json!({"content":err.downcast_ref::<api::Public>().map_or("Không thể xử lý lệnh. Kiểm tra tham số, quyền và kết nối.",|e|e.0)}));
    response["allowed_mentions"] = json!({"parse":[]});
    response["content"] = json!(cut(text(&response["content"]), 1950));
    a.discord(
        "PATCH",
        &format!("/webhooks/{}/{token}/messages/@original", a.bot_id),
        Some(response),
    )
    .await?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn command_permissions() {
        assert!(!permitted(0, "ban"));
        assert!(!permitted(2, "ban"));
        assert!(permitted(8, "kick"));
        assert!(permitted(1 << 40, "timeout"));
        assert!(permitted(0, "roll"));
        let mut names = std::collections::HashSet::new();
        for cmd in commands() {
            assert!(names.insert(text(&cmd["name"])));
            assert!(text(&cmd["description"]).chars().count() <= 100);
        }
    }
}
