use super::*;
use api::{Public, number};
use futures_util::{SinkExt, StreamExt};
use rand::seq::SliceRandom;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};

#[derive(Default)]
pub struct Music {
    session: RwLock<String>,
    info: RwLock<V>,
    online: AtomicBool,
    players: RwLock<HashMap<String, Arc<Mutex<Player>>>>,
    searches: Mutex<HashMap<String, Search>>,
}
struct Search {
    guild: String,
    user: String,
    expires: Instant,
    tracks: Vec<V>,
}
#[derive(Default, Clone)]
struct Player {
    channel: String,
    last: String,
    text: String,
    session: String,
    endpoint: String,
    token: String,
    current: V,
    queue: VecDeque<V>,
    position: i64,
    volume: i32,
    paused: bool,
    connected: bool,
    repeat: String,
    history: String,
    empty: Option<Instant>,
    pending: Option<Instant>,
    failures: u8,
}
impl Player {
    fn new(vol: i32) -> Self {
        Self {
            volume: vol,
            repeat: "off".into(),
            ..Default::default()
        }
    }
    fn view(&self, g: &str, full: bool) -> V {
        let mut v = json!({"guildId":g,"voiceChannelId":self.channel,"lastChannelId":self.last,"inVoice":!self.channel.is_empty()&&!self.session.is_empty(),"currentTrack":self.current,
            "positionMs":self.position,"paused":self.paused,"volume":self.volume,"loop":self.repeat,"queueLength":self.queue.len(),"connected":self.connected,
            "queueDurationMs":self.queue.iter().map(|t|t["info"]["length"].as_i64().unwrap_or(0)).sum::<i64>(),"halted":self.channel.is_empty()&&!self.current.is_null()});
        if full {
            v["queue"] = json!(self.queue.iter().take(200).collect::<Vec<_>>())
        }
        v
    }
    fn voice(&self) -> Option<V> {
        if [&self.session, &self.endpoint, &self.token, &self.channel]
            .iter()
            .any(|s| s.is_empty())
        {
            return None;
        }
        Some(
            json!({"sessionId":self.session,"token":self.token,"endpoint":self.endpoint,"channelId":self.channel}),
        )
    }
    fn playback(&self) -> V {
        let mut data = json!({"volume":self.volume,"paused":self.paused,"track":{"encoded":self.current["encoded"]}});
        if !self.current.is_null() {
            data["track"]["userData"] = json!({"qid":self.current["id"]});
            if self.current["info"]["isStream"] != true {
                data["position"] = json!(self.position);
            }
        }
        data
    }
    fn matches_track(&self, track: &V) -> bool {
        if self.current.is_null() {
            return false;
        }
        // YouTube can re-encode a track. Queue IDs distinguish duplicate requests.
        if let Some(qid) = track["userData"]["qid"]
            .as_str()
            .or_else(|| track["userData"]["id"].as_str())
        {
            return self.current["id"] == qid;
        }
        let identifier = text(&track["info"]["identifier"]);
        (!identifier.is_empty()
            && self.current["info"]["identifier"] == identifier
            && self.current["info"]["sourceName"] == track["info"]["sourceName"])
            || (track["encoded"].is_string() && track["encoded"] == self.current["encoded"])
    }
    fn advance(&mut self, natural: bool) {
        if natural && !self.current.is_null() && self.repeat == "queue" {
            self.queue.push_back(self.current.clone());
        }
        if !natural || self.repeat != "track" {
            self.current = self.queue.pop_front().unwrap_or_default();
        }
        self.position = 0;
        self.paused = false;
    }
    fn reorder(&mut self, from: usize, to: Option<usize>) -> Result<()> {
        ensure!(
            from < self.queue.len() && to.is_none_or(|n| n < self.queue.len()),
            Public("Vị trí không hợp lệ.")
        );
        let track = self.queue.remove(from).unwrap();
        if let Some(n) = to {
            self.queue.insert(n, track);
        }
        Ok(())
    }
}
impl Music {
    pub fn connected(&self) -> bool {
        self.online.load(Relaxed)
    }
    async fn list(&self) -> Vec<(String, Arc<Mutex<Player>>)> {
        self.players
            .read()
            .await
            .iter()
            .map(|(g, p)| (g.clone(), p.clone()))
            .collect()
    }
    async fn player(&self, g: &str, vol: i32) -> Arc<Mutex<Player>> {
        self.players
            .write()
            .await
            .entry(g.to_owned())
            .or_insert_with(|| Arc::new(Mutex::new(Player::new(vol))))
            .clone()
    }
    pub async fn title(&self) -> Option<String> {
        for (_, p) in self.list().await {
            let p = p.lock().await;
            if p.connected && !p.paused && !p.current.is_null() {
                return Some(text(&p.current["info"]["title"]).into());
            }
        }
        None
    }
    pub async fn status(&self, full: bool) -> V {
        let mut players = vec![];
        let (mut active, mut queued) = (0, 0);
        for (g, p) in self.list().await {
            let p = p.lock().await;
            if p.channel.is_empty() && p.current.is_null() && p.queue.is_empty() {
                continue;
            }
            if !p.current.is_null() {
                active += 1
            }
            queued += p.queue.len();
            players.push(p.view(&g, full));
        }
        let info = self.info.read().await;
        let plugins: Vec<_> = array(&info["plugins"])
            .iter()
            .map(|p| text(&p["name"]))
            .collect();
        let mut out = json!({"connected":self.connected(),"activeTracks":active,"queuedTracks":queued,"nodeVersion":text(&info["version"]["semver"]),"sources":array(&info["sourceManagers"]),"plugins":plugins});
        out[if full { "players" } else { "sessions" }] = json!(players);
        out
    }
}
pub async fn status(a: &App, full: bool) -> V {
    let mut data = a.music.status(full).await;
    let guilds = a.bot.guilds.read().await;
    let channels = a.bot.channels.read().await;
    if let Some(players) = data[if full { "players" } else { "sessions" }].as_array_mut() {
        for p in players {
            if let Some(name) = guilds.get(text(&p["guildId"])) {
                p["guildName"] = json!(name);
            }
            if let Some(name) = channels.get(text(&p["voiceChannelId"])) {
                p["voiceChannelName"] = json!(name);
            }
        }
    }
    data
}
async fn lava(a: &App, m: &str, path: &str, body: Option<V>) -> Result<V> {
    let mut req = a
        .http
        .request(m.parse()?, format!("{}/v4/{path}", a.lava_url))
        .header("Authorization", &a.lava_password);
    if let Some(v) = body {
        req = req.json(&v);
    }
    let res = req.send().await?;
    if res.status() == 204 || m == "DELETE" && res.status() == 404 {
        return Ok(V::Null);
    }
    ensure!(
        res.status().is_success(),
        Public("Lavalink từ chối yêu cầu phát nhạc.")
    );
    Ok(res.json().await?)
}
async fn patch(a: &App, g: &str, v: V) -> Result<()> {
    ensure!(a.music.connected(), Public("Lavalink chưa kết nối."));
    let sid = a.music.session.read().await.clone();
    lava(a, "PATCH", &format!("sessions/{sid}/players/{g}"), Some(v)).await?;
    Ok(())
}
fn join(a: &App, g: &str, c: Option<&str>) -> Result<()> {
    a.bot
        .send(json!({"op":4,"d":{"guild_id":g,"channel_id":c,"self_mute":false,"self_deaf":true}}))
}
async fn end(a: &App, p: &mut Player, reason: &str) -> Result<()> {
    if !p.history.is_empty() {
        sqlx::query(
            r#"UPDATE "TrackHistory" SET "endedAt"=NOW(),"endReason"=$1,"playedMs"=$2 WHERE id=$3"#,
        )
        .bind(reason)
        .bind(p.position)
        .bind(&p.history)
        .execute(&a.db)
        .await?;
        p.history.clear();
    }
    Ok(())
}
async fn save(a: &App, g: &str, p: &Player) -> Result<()> {
    if p.current.is_null() && p.queue.is_empty() {
        sqlx::query(r#"DELETE FROM "MusicSession" WHERE "guildId"=$1"#)
            .bind(g)
            .execute(&a.db)
            .await?;
    } else {
        sqlx::query(r#"INSERT INTO "MusicSession"("guildId","voiceChannelId","textChannelId","currentTrack",queue,"positionMs",paused,volume,"loopMode") VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9)
        ON CONFLICT("guildId") DO UPDATE SET "voiceChannelId"=$2,"textChannelId"=$3,"currentTrack"=$4,queue=$5,"positionMs"=$6,paused=$7,volume=$8,"loopMode"=$9,"updatedAt"=NOW()"#)
        .bind(g).bind(&p.last).bind(&p.text).bind(&p.current).bind(json!(p.queue)).bind(p.position).bind(p.paused).bind(p.volume).bind(&p.repeat).execute(&a.db).await?;
    }
    Ok(())
}
pub async fn flush(a: &App) -> Result<()> {
    for (g, p) in a.music.list().await {
        let p = p.lock().await;
        if !p.channel.is_empty() {
            save(a, &g, &p).await?;
        }
    }
    Ok(())
}
async fn listeners(a: &App, c: &str) -> bool {
    !c.is_empty()
        && a.bot.voices.read().await.iter().any(|((_, u), v)| {
            u != &a.bot_id && v["channel_id"] == c && v["member"]["user"]["bot"] != true
        })
}
async fn recover(a: &App) -> Result<()> {
    let records:Vec<V>=sqlx::query_scalar(r#"SELECT to_jsonb(s) FROM "MusicSession" s JOIN "GuildConfig" g USING ("guildId") WHERE g."botEnabled" AND s."updatedAt">NOW()-interval '24 hours'"#).fetch_all(&a.db).await?;
    for v in records {
        let g = text(&v["guildId"]);
        let c = text(&v["voiceChannelId"]);
        let mut p = Player::new(v["volume"].as_i64().unwrap_or(50) as i32);
        p.last = c.into();
        p.text = text(&v["textChannelId"]).into();
        p.current = v["currentTrack"].clone();
        p.queue = array(&v["queue"]).iter().cloned().collect();
        p.position = v["positionMs"].as_i64().unwrap_or(0);
        p.paused = v["paused"] == true;
        p.repeat = text(&v["loopMode"]).into();
        let resume = listeners(a, c).await;
        if resume {
            p.channel = c.into();
            p.pending = Some(Instant::now());
        }
        let mut map = a.music.players.write().await;
        if !map.contains_key(g) {
            map.insert(g.into(), Arc::new(Mutex::new(p)));
            if resume {
                join(a, g, Some(c))?;
            }
        }
    }
    Ok(())
}
async fn sync_voice(a: &App, g: &str, p: &mut Player) -> Result<()> {
    if let Some(voice) = p.voice() {
        let mut data = if p.pending.is_some() && !p.current.is_null() {
            p.playback()
        } else {
            json!({})
        };
        data["voice"] = voice;
        patch(a, g, data).await?;
        p.pending = None;
    }
    Ok(())
}
pub async fn voice_server(a: &App, g: &str, d: &V) -> Result<()> {
    let Some(p) = a.music.players.read().await.get(g).cloned() else {
        return Ok(());
    };
    let mut p = p.lock().await;
    p.endpoint = text(&d["endpoint"]).into();
    p.token = text(&d["token"]).into();
    sync_voice(a, g, &mut p).await
}
pub async fn voice_state(a: &App, g: &str, d: &V) -> Result<()> {
    let Some(p) = a.music.players.read().await.get(g).cloned() else {
        return Ok(());
    };
    let mut p = p.lock().await;
    p.channel = text(&d["channel_id"]).into();
    if p.channel.is_empty() {
        p.connected = false;
        p.endpoint.clear();
        p.session.clear();
        p.token.clear();
        p.pending = None;
        end(a, &mut p, "disconnected").await?;
        return save(a, g, &p).await;
    }
    p.last = p.channel.clone();
    p.session = text(&d["session_id"]).into();
    sync_voice(a, g, &mut p).await
}
async fn started(a: &App, g: &str, p: &mut Player) -> Result<()> {
    if !p.history.is_empty() || p.current.is_null() {
        return Ok(());
    }
    let t = &p.current;
    let info = &t["info"];
    let h = uid();
    sqlx::query(r#"INSERT INTO "TrackHistory"(id,"guildId",title,author,uri,"sourceName",identifier,"lengthMs","requestedById","requestedByName") VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)"#)
    .bind(&h).bind(g).bind(text(&info["title"])).bind(text(&info["author"])).bind(text(&info["uri"])).bind(text(&info["sourceName"])).bind(text(&info["identifier"])).bind(info["length"].as_i64().unwrap_or(0)).bind(text(&t["requestedBy"])).bind(text(&t["requestedByName"])).execute(&a.db).await?;
    p.history = h;
    let cfg = a.guild(g).await?;
    let c = cfg["musicChannelId"].as_str().unwrap_or(&p.text);
    if cfg["announceNowPlaying"] == true && id(c) {
        let buttons: Vec<_> = [
            ("pause", "Tạm dừng"),
            ("resume", "Tiếp tục"),
            ("skip", "Bỏ qua"),
            ("queue", "Hàng chờ"),
            ("leave", "Rời kênh"),
        ]
        .iter()
        .map(
            |(n, label)| json!({"type":2,"style":2,"label":label,"custom_id":format!("music:{n}")}),
        )
        .collect();
        let payload = json!({"content":format!("Đang phát **{}** · {}",cut(text(&info["title"]),200),cut(text(&info["author"]),100)),"components":[{"type":1,"components":buttons}]});
        let (app, c) = (a.clone(), c.to_owned());
        tokio::spawn(async move {
            let _ = app.post(&c, payload).await;
        });
    }
    Ok(())
}
async fn event(a: &App, d: &V) -> Result<()> {
    let g = text(&d["guildId"]);
    let Some(p) = a.music.players.read().await.get(g).cloned() else {
        return Ok(());
    };
    let mut p = p.lock().await;
    if p.channel.is_empty() {
        return Ok(());
    }
    if d["op"] == "playerUpdate" {
        p.connected = d["state"]["connected"] == true;
        if !p.current.is_null() && p.pending.is_none() {
            p.position = d["state"]["position"].as_i64().unwrap_or(p.position);
            if p.position > 3000 {
                p.failures = 0
            }
        }
        return Ok(());
    }
    if d["type"] == "WebSocketClosedEvent" {
        p.connected = false;
        p.pending = Some(Instant::now());
        return Ok(());
    }
    if !p.matches_track(&d["track"]) {
        return Ok(());
    }
    match text(&d["type"]) {
        "TrackStartEvent" => started(a, g, &mut p).await?,
        "TrackExceptionEvent" => {
            a.log("warn", "Lỗi phát bài trên Lavalink").await;
        }
        "TrackEndEvent" | "TrackStuckEvent" => {
            let reason = text(&d["reason"]);
            if matches!(reason, "replaced" | "stopped") {
                return Ok(());
            }
            end(a, &mut p, reason).await?;
            if reason != "finished" {
                p.failures = p.failures.saturating_add(1);
            }
            if p.failures >= 3 {
                p.current = V::Null;
                p.position = 0;
                a.log("warn", "Tạm dừng sau 3 bài lỗi liên tiếp").await;
            } else {
                p.advance(reason == "finished");
            }
            save(a, g, &p).await?;
            if !p.current.is_null() {
                patch(a, g, p.playback()).await?;
            }
        }
        _ => {}
    }
    Ok(())
}
async fn socket(a: &App) -> Result<()> {
    let url = a.lava_url.replacen("http", "ws", 1);
    let mut request = format!("{url}/v4/websocket").into_client_request()?;
    let headers = request.headers_mut();
    headers.insert("authorization", a.lava_password.parse()?);
    headers.insert("user-id", a.bot_id.parse()?);
    headers.insert("client-name", "discord-control/3.0".parse()?);
    let previous = a.music.session.read().await.clone();
    if !previous.is_empty() {
        headers.insert("session-id", previous.parse()?);
    }
    let (mut ws, _) =
        tokio::time::timeout(Duration::from_secs(15), connect_async(request)).await??;
    while let Some(packet) = ws.next().await {
        match packet? {
            Message::Ping(v) => {
                ws.send(Message::Pong(v)).await?;
            }
            Message::Text(raw) => {
                let d: V = serde_json::from_str(&raw)?;
                match text(&d["op"]) {
                    "ready" => {
                        let sid = text(&d["sessionId"]);
                        ensure!(!sid.is_empty());
                        *a.music.session.write().await = sid.into();
                        lava(
                            a,
                            "PATCH",
                            &format!("sessions/{sid}"),
                            Some(json!({"resuming":true,"timeout":60})),
                        )
                        .await?;
                        *a.music.info.write().await = lava(a, "GET", "info", None).await?;
                        a.music.online.store(true, Relaxed);
                        if oauth::restore(a).await.is_err() {
                            a.log("warn", "Không thể áp dụng OAuth đã lưu").await;
                        }
                        if previous.is_empty() {
                            let a = a.clone();
                            tokio::spawn(async move {
                                tokio::time::sleep(Duration::from_secs(5)).await;
                                if recover(&a).await.is_err() {
                                    a.log("warn", "Không thể khôi phục hàng chờ").await;
                                }
                            });
                        } else if d["resumed"] != true {
                            for (g, p) in a.music.list().await {
                                let mut p = p.lock().await;
                                if !p.channel.is_empty() {
                                    p.pending = Some(Instant::now());
                                    sync_voice(a, &g, &mut p).await?;
                                }
                            }
                        }
                        a.log("info", "Lavalink đã kết nối").await;
                    }
                    "playerUpdate" | "event" if event(a, &d).await.is_err() => {
                        a.log("warn", "Không xử lý được sự kiện Lavalink").await;
                    }
                    _ => {}
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }
    Ok(())
}
async fn monitor(a: App) {
    loop {
        tokio::time::sleep(Duration::from_secs(15)).await;
        if !a.bot.ready() || !a.music.connected() {
            continue;
        }
        for (g, p) in a.music.list().await {
            let mut p = p.lock().await;
            if p.channel.is_empty() {
                continue;
            }
            let Ok(cfg) = a.guild(&g).await else { continue };
            let delay = cfg["emptyLeaveSeconds"].as_u64().unwrap_or(0);
            if delay > 0 && !listeners(&a, &p.channel).await {
                if p.empty.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(delay)
                {
                    let _ = save(&a, &g, &p).await;
                    let _ = join(&a, &g, None);
                    continue;
                }
            } else {
                p.empty = None
            }
            if p.pending
                .is_some_and(|t| t.elapsed() > Duration::from_secs(20))
            {
                p.pending = Some(Instant::now());
                let _ = join(&a, &g, Some(&p.channel));
            }
        }
        if flush(&a).await.is_err() {
            a.log("warn", "Không lưu được hàng chờ").await;
        }
    }
}
pub async fn run(a: App) {
    tokio::spawn(monitor(a.clone()));
    let mut delay = 1;
    loop {
        if socket(&a).await.is_err() {
            a.log("warn", "Mất kết nối Lavalink, đang thử lại").await;
        }
        if a.music.online.swap(false, Relaxed) {
            delay = 1
        }
        tokio::time::sleep(Duration::from_secs(delay)).await;
        delay = (delay * 2).min(30);
    }
}

async fn load(a: &App, query: &str, search: bool) -> Result<Vec<V>> {
    let query = query.trim();
    ensure!(!query.is_empty());
    let identifier = if search {
        format!("ytsearch:{query}")
    } else if [
        "https://",
        "http://",
        "ytsearch:",
        "scsearch:",
        "ytmsearch:",
    ]
    .iter()
    .any(|p| query.starts_with(p))
    {
        query.into()
    } else {
        format!("ytsearch:{query}")
    };
    let mut url = reqwest::Url::parse(&format!("{}/v4/loadtracks", a.lava_url))?;
    url.query_pairs_mut().append_pair("identifier", &identifier);
    let data = lava(
        a,
        "GET",
        &format!("loadtracks?{}", url.query().unwrap_or("")),
        None,
    )
    .await?;
    let mut tracks = match text(&data["loadType"]) {
        "track" => vec![data["data"].clone()],
        "playlist" => array(&data["data"]["tracks"]).to_vec(),
        "search" => array(&data["data"])
            .iter()
            .take(if search { 10 } else { 1 })
            .cloned()
            .collect(),
        _ => vec![],
    };
    tracks.retain(|v| v["encoded"].is_string() && v["info"]["title"].is_string());
    ensure!(
        !tracks.is_empty(),
        Public("Không tìm thấy bài hát có thể phát.")
    );
    Ok(tracks)
}
fn seek(s: &str) -> Result<i64> {
    let mut seconds = 0_i64;
    let parts = s.split(':').collect::<Vec<_>>();
    ensure!(parts.len() <= 3);
    for (i, t) in parts.iter().enumerate() {
        let n = t.parse::<i64>()?;
        ensure!((0..=864000).contains(&n) && (i == 0 || n < 60));
        seconds = seconds * 60 + n;
    }
    Ok(seconds * 1000)
}
struct Request<'a> {
    name: &'a str,
    opts: &'a V,
    voice: &'a str,
    channel: &'a str,
    user: &'a str,
    username: &'a str,
    tracks: Vec<V>,
}
async fn execute(a: &App, cfg: &V, r: Request<'_>) -> Result<V> {
    let g = text(&cfg["guildId"]);
    let player = a
        .music
        .player(g, cfg["musicVolume"].as_i64().unwrap_or(50) as i32)
        .await;
    let mut lock = player.lock().await;
    let mut p = lock.clone();
    let o = r.opts;
    if r.name == "queue" {
        let size = a.system().await?["queuePageSize"]
            .as_u64()
            .unwrap_or(10)
            .clamp(5, 25) as usize;
        let pages = p.queue.len().div_ceil(size).max(1);
        let page = (o["page"].as_u64().unwrap_or(0) as usize).min(pages - 1);
        let mut out = format!(
            "**Hàng chờ · {} bài** · {}/{}",
            p.queue.len(),
            page + 1,
            pages
        );
        for (i, t) in p.queue.iter().enumerate().skip(page * size).take(size) {
            out += &format!("\n{}. {}", i + 1, cut(text(&t["info"]["title"]), 62));
        }
        let mut reply = json!({"content":out});
        if pages > 1 {
            reply["components"] = json!([{"type":1,"components":[{"type":2,"style":2,"custom_id":format!("page:{}",page.saturating_sub(1)),"disabled":page==0,"label":"Trước"},{"type":2,"style":2,"custom_id":format!("page:{}",page+1),"disabled":page+1>=pages,"label":"Sau"}]}]);
        }
        return Ok(reply);
    }
    if r.name == "nowplaying" {
        ensure!(!p.current.is_null(), Public("Chưa phát bài nào."));
        return Ok(
            json!({"content":format!("**{}** · {} / {} giây",text(&p.current["info"]["title"]),p.position/1000,p.current["info"]["length"].as_i64().unwrap_or(0)/1000)}),
        );
    }
    let public = !r.user.is_empty();
    if public {
        ensure!(
            !r.voice.is_empty()
                && (p.channel == r.voice
                    || (p.channel.is_empty()
                        && matches!(r.name, "resume" | "join" | "summon" | "play"))),
            Public("Bạn cần ở cùng kênh thoại với bot.")
        );
        ensure!(
            a.bot.channel(g, r.user).await == r.voice,
            Public("Hãy vào kênh thoại đích trước.")
        );
    }
    let mut msg = format!("Đã thực hiện /{}.", r.name);
    let mut update = V::Null;
    let mut change_track = false;
    match r.name {
        "join" | "summon" | "play" | "resume" => {
            let needs_join = p.channel.is_empty();
            let dest = if needs_join {
                if !r.voice.is_empty() {
                    r.voice
                } else {
                    &p.last
                }
            } else {
                &p.channel
            }
            .to_owned();
            ensure!(id(&dest), Public("Hãy chọn một kênh thoại."));
            ensure!(a.music.connected(), Public("Lavalink chưa kết nối."));
            if needs_join {
                a.validate_channel(g, &dest, true).await?;
            }
            if r.name == "play" {
                let limit = cfg["playlistLimit"]
                    .as_u64()
                    .unwrap_or_else(|| setting("MUSIC_PLAYLIST_MAX_ITEMS").parse().unwrap_or(100))
                    .clamp(1, 500) as usize;
                let max = cfg["maxQueueLength"].as_u64().unwrap_or(500) as usize;
                let count = r
                    .tracks
                    .len()
                    .min(limit)
                    .min(max.saturating_sub(p.queue.len()));
                ensure!(count > 0, Public("Hàng chờ đã đầy."));
                for mut t in r.tracks.into_iter().take(count) {
                    t["id"] = json!(uid());
                    t["requestedBy"] = json!(r.user);
                    t["requestedByName"] = json!(r.username);
                    p.queue.push_back(t);
                }
                msg = format!("Đã thêm {count} bài vào hàng chờ.");
            }
            if !r.channel.is_empty() {
                p.text = r.channel.into();
            }
            if r.name == "resume" {
                ensure!(
                    !p.current.is_null() || !p.queue.is_empty(),
                    Public("Không có bài để tiếp tục.")
                );
                p.paused = false;
                update = json!({"paused":false});
            }
            if p.current.is_null() && !p.queue.is_empty() {
                p.advance(false);
                p.failures = 0;
                change_track = true;
            }
            if needs_join {
                p.last = dest.clone();
                p.channel = dest;
                p.pending = Some(Instant::now());
                p.empty = None;
                join(a, g, Some(&p.channel))?;
            }
        }
        "pause" => {
            ensure!(!p.current.is_null());
            p.paused = true;
            update = json!({"paused":true});
        }
        "volume" => {
            p.volume = number(o, "value", 0, 200)?;
            update = json!({"volume":p.volume});
        }
        "loop" => {
            let mode = text(&o["mode"]);
            ensure!(matches!(mode, "track" | "queue" | "off"));
            p.repeat = mode.into();
        }
        "shuffle" => {
            p.queue.make_contiguous().shuffle(&mut rand::thread_rng());
        }
        "clear" => {
            p.queue.clear();
        }
        "seek" => {
            let pos = if let Some(v) = o["positionMs"].as_i64() {
                v
            } else {
                seek(text(&o["time"]))?
            };
            ensure!(
                p.current["info"]["isSeekable"] == true
                    && pos >= 0
                    && pos < p.current["info"]["length"].as_i64().unwrap_or(0),
                Public("Không thể tua tới vị trí này.")
            );
            p.position = pos;
            update = json!({"position":pos});
        }
        "remove" | "move" => {
            let from = if let Some(k) = o["trackId"].as_str() {
                p.queue.iter().position(|v| v["id"] == k).context("track")?
            } else {
                (number(
                    o,
                    if r.name == "move" { "from" } else { "position" },
                    1,
                    2000,
                )? - 1) as usize
            };
            let to = if r.name == "move" {
                let offset = if public { 1 } else { 0 };
                Some((number(o, "to", offset, 2000)? - offset) as usize)
            } else {
                None
            };
            p.reorder(from, to)?;
        }
        "skip" if o["position"].is_number() && o["all"] != true => {
            p.reorder((number(o, "position", 1, 2000)? - 1) as usize, None)?
        }
        "skip" | "stop" | "leave" => {
            if r.name != "skip" || o["all"] == true {
                p.queue.clear();
            }
            p.advance(false);
            change_track = true;
            if r.name == "leave" {
                if a.music.connected() {
                    lava(
                        a,
                        "DELETE",
                        &format!("sessions/{}/players/{g}", a.music.session.read().await),
                        None,
                    )
                    .await?;
                }
                join(a, g, None)?;
                p.channel.clear();
                p.session.clear();
                p.endpoint.clear();
                p.token.clear();
                p.connected = false;
                p.pending = None;
            }
        }
        _ => anyhow::bail!("action"),
    }
    if change_track {
        update = p.playback();
    }
    if !update.is_null() && !p.channel.is_empty() && p.pending.is_none() {
        patch(a, g, update).await?;
    }
    if change_track && !lock.history.is_empty() {
        end(a, &mut lock, r.name).await?;
        p.history.clear();
    }
    *lock = p;
    save(a, g, &lock).await?;
    Ok(json!({"content":msg}))
}
pub async fn command(a: &App, d: &V, cfg: &V, n: &str, o: &V) -> Result<V> {
    let (u, g) = (text(&d["member"]["user"]["id"]), text(&d["guild_id"]));
    let mut opts = o.clone();
    if let Some(page) = text(&d["data"]["custom_id"]).strip_prefix("page:") {
        opts["page"] = json!(page.parse::<u32>()?);
    }
    let mut voice = a.bot.channel(g, u).await;
    if let Some(c) = o["channel"].as_str() {
        voice = c.into();
    }
    let mut tracks = Vec::new();
    let mut name = n;
    if matches!(n, "search" | "play") {
        ensure!(!voice.is_empty(), Public("Bạn cần vào kênh thoại trước."));
        if let Some(key) = text(&d["data"]["custom_id"]).strip_prefix("pick:") {
            let mut searches = a.music.searches.lock().await;
            let s = searches.get(key).context("search")?;
            ensure!(
                s.guild == g && s.user == u && s.expires > Instant::now(),
                Public("Lượt tìm đã hết hạn.")
            );
            let idx = text(&d["data"]["values"][0]).parse::<usize>()?;
            tracks.push(s.tracks.get(idx).context("index")?.clone());
            searches.remove(key);
            name = "play";
        } else {
            tracks = load(a, text(&o["query"]), n == "search").await?;
            if n == "search" {
                let key = uid();
                let choices:Vec<_>=tracks.iter().enumerate().map(|(i,t)|json!({"label":cut(text(&t["info"]["title"]),90),"value":i.to_string()})).collect();
                let mut searches = a.music.searches.lock().await;
                searches.retain(|_, v| v.expires > Instant::now());
                searches.insert(
                    key.clone(),
                    Search {
                        user: u.into(),
                        guild: g.into(),
                        expires: Instant::now() + Duration::from_secs(120),
                        tracks,
                    },
                );
                return Ok(
                    json!({"content":"Chọn bài trong 2 phút","components":[{"type":1,"components":[{"type":3,"custom_id":format!("pick:{key}"),"options":choices}]}]}),
                );
            }
        }
    }
    execute(
        a,
        cfg,
        Request {
            name,
            opts: &opts,
            voice: &voice,
            user: u,
            username: text(&d["member"]["user"]["username"]),
            channel: text(&d["channel_id"]),
            tracks,
        },
    )
    .await
}
pub async fn admin(a: &App, g: &str, m: &str, rest: &[&str], v: &V, username: &str) -> Result<V> {
    ensure!(a.mode != "web", Public("Bot không chạy ở chế độ web."));
    let cfg = a.guild(g).await?;
    let mut o = v.clone();
    let mut tracks = vec![];
    let name = match (m, rest) {
        ("POST", ["control"]) => {
            let n = text(&v["action"]);
            ensure!(matches!(
                n,
                "pause" | "resume" | "skip" | "stop" | "leave" | "shuffle" | "clear"
            ));
            n
        }
        ("POST", [n @ ("volume" | "loop" | "seek")]) => n,
        ("POST", ["tracks"]) => {
            tracks = load(a, text(&v["query"]), false).await?;
            "play"
        }
        ("DELETE", ["queue", key]) => {
            o = json!({"trackId":key});
            "remove"
        }
        ("POST", ["queue", key, "move"]) => {
            ensure!(o.is_object());
            o["trackId"] = json!(key);
            "move"
        }
        _ => anyhow::bail!("music route"),
    };
    execute(
        a,
        &cfg,
        Request {
            name,
            opts: &o,
            voice: text(&v["voiceChannelId"]),
            user: "",
            username,
            channel: "",
            tracks,
        },
    )
    .await?;
    Ok(ok())
}
pub async fn sync(a: &App, g: &str, enabled: bool, volume: i32) -> Result<()> {
    if !a.music.players.read().await.contains_key(g) {
        return Ok(());
    }
    let opts = json!({"value":volume});
    execute(
        a,
        &json!({"guildId":g}),
        Request {
            name: if enabled { "volume" } else { "leave" },
            opts: &opts,
            voice: "",
            user: "",
            username: "",
            channel: "",
            tracks: vec![],
        },
    )
    .await?;
    Ok(())
}
#[cfg(test)]
pub async fn test_playback(db: PgPool, g: &str, u: &str, c: &str) -> Result<()> {
    use axum::{Json, Router, body::Bytes, http::Uri};
    use twilight_gateway::{Intents, Shard, ShardId};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}", listener.local_addr()?);
    let mut app = server(db, "all".into(), uid())?;
    let config = Arc::get_mut(&mut app).unwrap();
    config.discord_url = url.clone();
    config.lava_url = url;
    config.lava_password = "mock".into();
    config.discord_token = "mock".into();
    config.bot_id = "555555555555555555".into();
    let shard = Shard::new(ShardId::ONE, "mock".into(), Intents::GUILDS);
    config
        .bot
        .sender
        .set(shard.sender())
        .ok()
        .context("gateway")?;
    config.music.online.store(true, Relaxed);
    *config.music.session.write().await = "test".into();
    let requests = Arc::new(Mutex::new(Vec::<(String, V)>::new()));
    let calls = requests.clone();
    let guild = g.to_owned();
    let router = Router::new().fallback(move |uri: Uri, body: Bytes| {
        let calls = calls.clone();
        let guild = guild.clone();
        async move {
            calls.lock().await.push((
                uri.path().to_owned(),
                serde_json::from_slice(&body).unwrap_or_default(),
            ));
            Json(match uri.path() {
                "/v4/loadtracks" => json!({"loadType":"playlist","data":{"tracks":[
                    {"encoded":"first","info":{"title":"one","length":60000,"isSeekable":true}},
                    {"encoded":"second","info":{"title":"two","length":60000,"isSeekable":true}}
                ]}}),
                p if p.starts_with("/channels/") => json!({"guild_id":guild,"type":2}),
                _ => json!({}),
            })
        }
    });
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    events::dispatch(
        &app,
        "VOICE_STATE_UPDATE",
        &json!({"guild_id":g,"user_id":u,"channel_id":c}),
    )
    .await?;
    let mut cmd = json!({"id":"fixture","token":"mock","guild_id":g,"channel_id":c,"member":{"permissions":"0","user":{"id":u,"username":"dj"}},"data":{"name":"play","options":[{"name":"query","value":"music"}]}});
    discord::interaction(&app, &cmd).await?;
    let view = app.music.status(true).await;
    assert_eq!(view["players"][0]["queueLength"], 1);
    events::dispatch(
        &app,
        "VOICE_SERVER_UPDATE",
        &json!({"guild_id":g,"token":"test-only","endpoint":"voice"}),
    )
    .await?;
    events::dispatch(
        &app,
        "VOICE_STATE_UPDATE",
        &json!({"guild_id":g,"user_id":app.bot_id,"channel_id":c,"session_id":"test-session"}),
    )
    .await?;
    assert!(
        requests
            .lock()
            .await
            .iter()
            .any(|(_, v)| v["voice"]["channelId"] == c && v["track"]["encoded"] == "first")
    );
    event(
        &app,
        &json!({"guildId":g,"type":"TrackStartEvent","track":{"encoded":"first"}}),
    )
    .await?;
    event(
        &app,
        &json!({"guildId":g,"op":"playerUpdate","state":{"connected":true,"position":5000}}),
    )
    .await?;
    cmd["data"] = json!({"name":"pause"});
    discord::interaction(&app, &cmd).await?;
    assert_eq!(app.music.status(true).await["players"][0]["paused"], true);
    let qid = &view["players"][0]["currentTrack"]["id"];
    event(&app,&json!({"guildId":g,"type":"TrackEndEvent","reason":"finished","track":{"encoded":"first","userData":{"qid":"stale"}}})).await?;
    assert_eq!(
        app.music.status(true).await["players"][0]["currentTrack"]["id"],
        *qid
    );
    event(&app,&json!({"guildId":g,"type":"TrackEndEvent","reason":"finished","track":{"encoded":"reencoded","userData":{"qid":qid}}})).await?;
    let restored = server(app.db.clone(), "web".into(), uid())?;
    recover(&restored).await?;
    let saved = restored.music.status(true).await;
    assert!(array(&saved["players"]).iter().any(|p| p["guildId"] == g
        && p["currentTrack"]["encoded"] == "second"
        && p["halted"] == true));
    let played: i64 = sqlx::query_scalar(
        r#"SELECT "playedMs" FROM "TrackHistory" WHERE "guildId"=$1 AND title='one'"#,
    )
    .bind(g)
    .fetch_one(&app.db)
    .await?;
    assert_eq!(played, 5000);
    task.abort();
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn queue_loop_and_skip() {
        let mut p = Player {
            current: json!(1),
            queue: VecDeque::from([json!(2), json!(3)]),
            repeat: "queue".into(),
            ..Default::default()
        };
        p.advance(true);
        assert_eq!(p.current, 2);
        assert_eq!(p.queue[1], 1);
        p.advance(false);
        assert_eq!(p.current, 3);
        assert_eq!(p.queue.len(), 1);
        assert!(p.reorder(0, Some(1)).is_err());
        assert_eq!(p.queue.len(), 1);
        p.repeat = "track".into();
        p.advance(true);
        assert_eq!(p.current, 3);
    }
    #[test]
    fn seek_time() {
        assert_eq!(seek("1:30").unwrap(), 90000);
        assert!(seek("1:60").is_err());
        assert!(seek("-1").is_err());
    }
    #[test]
    fn voice_secrets_not_in_api() {
        let p = Player {
            channel: "1".into(),
            session: "secret".into(),
            endpoint: "ep".into(),
            token: "secret".into(),
            ..Default::default()
        };
        assert_eq!(p.voice().unwrap()["channelId"], "1");
        assert!(!p.view("2", true).to_string().contains("secret"));
    }
}
