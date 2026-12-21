mod api;
mod auth;
mod community;
mod discord;
mod events;
mod jobs;
mod music;
mod oauth;
#[cfg(test)]
mod postgres_tests;

use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Utc};
use serde_json::{Value as V, json};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::{
    collections::{HashMap, VecDeque},
    env,
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::{Mutex, RwLock};

type App = Arc<Server>;
struct Server {
    db: PgPool,
    http: reqwest::Client,
    discord_url: String,
    discord_token: String,
    bot_id: String,
    lava_url: String,
    lava_password: String,
    mode: String,
    secret: String,
    started: DateTime<Utc>,
    auth: auth::Limits,
    bot: discord::Bot,
    music: music::Music,
    oauth: Mutex<oauth::OAuth>,
    logs: Mutex<VecDeque<V>>,
    log_file: Mutex<Option<tokio::fs::File>>,
}
fn setting(name: &str) -> String {
    env::var(name).unwrap_or_default()
}
fn uid() -> String {
    use rand::Rng;
    rand::thread_rng()
        .r#gen::<[u8; 24]>()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn text(v: &V) -> &str {
    v.as_str().unwrap_or_default()
}
fn id(s: &str) -> bool {
    (10..=20).contains(&s.len())
        && s.bytes().all(|x| x.is_ascii_digit())
        && s.parse::<u64>().is_ok_and(|x| x > 0)
}
fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
fn array(v: &V) -> &[V] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}
fn ids(s: &str) -> Vec<&str> {
    s.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .collect()
}
fn ok() -> V {
    json!({"ok":true})
}
impl Server {
    async fn load_logs(&self) -> Result<()> {
        tokio::fs::create_dir_all("runtime").await?;
        let mut history = Vec::new();
        for path in [
            "runtime/system.log.jsonl",
            "runtime/go-system.log.jsonl",
            "runtime/rust-system.log.jsonl",
        ] {
            let Ok(mut f) = tokio::fs::File::open(path).await else {
                continue;
            };
            let start = f.metadata().await?.len().saturating_sub(4 * 1024 * 1024);
            f.seek(std::io::SeekFrom::Start(start)).await?;
            let mut data = Vec::new();
            f.read_to_end(&mut data).await?;
            for line in data.split(|&b| b == b'\n') {
                if let Ok(v) = serde_json::from_slice::<V>(line)
                    && v["message"].is_string()
                    && v["createdAt"].is_string()
                {
                    history.push(v);
                }
            }
        }
        history.sort_by(|a, b| text(&b["createdAt"]).cmp(text(&a["createdAt"])));
        *self.logs.lock().await = history.into_iter().take(2000).collect();
        *self.log_file.lock().await = Some(
            tokio::fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open("runtime/rust-system.log.jsonl")
                .await?,
        );
        Ok(())
    }
    async fn log(&self, level: &str, message: &str) {
        eprintln!("{level}: {message}");
        let mut l = self.logs.lock().await;
        if l.len() >= 2000 {
            l.pop_back();
        }
        let row = json!({"id":uid(),"createdAt":Utc::now(),"level":level,"message":message});
        l.push_front(row.clone());
        drop(l);
        if let Some(f) = self.log_file.lock().await.as_mut()
            && f.write_all(format!("{row}\n").as_bytes()).await.is_err()
        {
            eprintln!("Unable to append runtime log");
        }
    }
    async fn guild(&self, g: &str) -> Result<V> {
        Ok(sqlx::query_scalar(
            r#"SELECT to_jsonb(g) FROM "GuildConfig" g WHERE "guildId"=$1 AND "botEnabled""#,
        )
        .bind(g)
        .fetch_one(&self.db)
        .await?)
    }
    async fn system(&self) -> Result<V> {
        Ok(
            sqlx::query_scalar(r#"SELECT to_jsonb(t) FROM "SystemConfig" t WHERE id=1"#)
                .fetch_one(&self.db)
                .await?,
        )
    }
}
#[derive(rust_embed::RustEmbed)]
#[folder = "migrations/"]
struct Migrations;
async fn migrate(db: &PgPool) -> Result<()> {
    let mut tx = db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(92310016)")
        .execute(&mut *tx)
        .await?;
    let installed: bool =
        sqlx::query_scalar(r#"SELECT to_regclass('public."AdminUser"') IS NOT NULL"#)
            .fetch_one(&mut *tx)
            .await?;
    let mut files: Vec<_> = Migrations::iter().collect();
    files.sort();
    for name in files {
        if installed && name.as_ref() < "20261102" {
            continue;
        }
        let file = Migrations::get(&name).context("migration")?;
        sqlx::raw_sql(std::str::from_utf8(&file.data)?)
            .execute(&mut *tx)
            .await?;
    }
    auth::bootstrap(&mut tx).await?;
    for c in discord::commands() {
        sqlx::query(r#"INSERT INTO "CommandPolicy" ("commandName","updatedAt") VALUES ($1,NOW()) ON CONFLICT DO NOTHING"#).bind(text(&c["name"])).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
#[tokio::main]
async fn main() -> Result<()> {
    let mode = env::var("APP_MODE").unwrap_or_else(|_| "all".into());
    ensure!(matches!(mode.as_str(), "all" | "web" | "bot"), "APP_MODE");
    let secret = setting("SESSION_SECRET");
    ensure!(secret.len() >= 16, "SESSION_SECRET");
    if mode != "web" {
        for key in [
            "DISCORD_TOKEN",
            "DISCORD_APPLICATION_ID",
            "LAVALINK_URL",
            "LAVALINK_PASSWORD",
        ] {
            ensure!(!setting(key).is_empty(), "{key} required");
        }
    }
    let db = PgPoolOptions::new()
        .max_connections(12)
        .after_connect(|c, _| {
            Box::pin(async move {
                sqlx::query("SET TIME ZONE 'UTC'").execute(c).await?;
                Ok(())
            })
        })
        .connect(&env::var("DATABASE_URL")?)
        .await?;
    migrate(&db).await?;
    let app = server(db, mode, secret)?;
    run(app).await
}
fn server(db: PgPool, mode: String, secret: String) -> Result<App> {
    Ok(Arc::new(Server {
        db,
        discord_url: "https://discord.com/api/v10".into(),
        discord_token: setting("DISCORD_TOKEN"),
        bot_id: setting("DISCORD_APPLICATION_ID"),
        lava_url: setting("LAVALINK_URL").trim_end_matches('/').into(),
        lava_password: setting("LAVALINK_PASSWORD"),
        mode,
        secret,
        started: Utc::now(),
        http: reqwest::Client::builder()
            .user_agent("DiscordBot (https://bot.thinnguyen.com, 3.0)")
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(18))
            .build()?,
        auth: Default::default(),
        bot: Default::default(),
        music: Default::default(),
        oauth: Default::default(),
        logs: Default::default(),
        log_file: Default::default(),
    }))
}
async fn run(app: App) -> Result<()> {
    if app.load_logs().await.is_err() {
        app.log(
            "warn",
            "Không ghi được tệp log runtime. Kiểm tra quyền thư mục.",
        )
        .await;
    }
    if app.mode != "web" {
        discord::start(app.clone()).await?;
    }
    tokio::spawn(jobs::run(app.clone()));
    if app.mode == "bot" {
        shutdown().await;
    } else {
        let addr = format!(
            "{}:{}",
            env::var("HOST").unwrap_or_else(|_| "0.0.0.0".into()),
            env::var("PORT").unwrap_or_else(|_| "3000".into())
        );
        let listener = tokio::net::TcpListener::bind(addr).await?;
        app.log("info", "Discord Control Rust đang chạy").await;
        axum::serve(
            listener,
            api::router(app.clone()).into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .with_graceful_shutdown(shutdown())
        .await?;
    }
    music::flush(&app).await?;
    app.db.close().await;
    Ok(())
}
async fn shutdown() {
    let mut sig =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM");
    tokio::select! {_=sig.recv()=>{},_=tokio::signal::ctrl_c()=>{}}
}
