# Discord Control

[![License: MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-red.svg)](LICENSE)

**English** · [Tiếng Việt](README.vi.md) · [Live website](https://bot.thinnguyen.com) · [Command catalog](frontend/src/services/catalog.json) · [Lavalink Rust](https://github.com/thinnguyendev/Lavalink-Rust)

Discord Control brings music, moderation and community tools to your Discord servers. Run the Rust bot and its React dashboard together, with [Lavalink Rust](https://github.com/thinnguyendev/Lavalink-Rust) handling audio on a separate service. Start a playlist with `/play`, reorder songs from the dashboard and use `/resume` to continue a saved queue.

[![Discord Control homepage with the interactive music player demo](docs/discord-control.jpg)](https://bot.thinnguyen.com)

## What you can do

| Area | In Discord | In the dashboard |
| --- | --- | --- |
| Music | `/play`, `/search`, `/queue`, `/seek`, `/loop` | Reorder tracks, adjust volume, browse history and diagnose playback. |
| Moderation | `/warn`, `/warnings`, `/timeout`, `/kick`, `/ban` | Review actions and reasons, and restrict commands to bot owners. |
| Community | `/announce`, `/poll`, `/giveaway`, `/members` | Schedule one-time, daily or weekly posts. Configure welcomes, temporary voice rooms and member counters. |
| Games and XP | `/daily`, `/hunt`, `/rank`, `/top`, `/roll`, `/coin`, `/rps` | Manage command access. Points and XP are separate for each server. |

The [shared catalog](frontend/src/services/catalog.json) defines **39 slash commands** for both registration and the public website. Moderation also checks Discord permissions and role hierarchy.

### Audit logs

Filter by server, action, actor, target, channel or date range (UTC+7). When Discord supplies an audit entry, the detail view shows its ID, reason and before/after values. Message edits and deletions keep event metadata, not message bodies. The actor may be unknown.

In **Máy chủ**, enable detailed logs to route moderation, members, messages, voice, channels and other server events separately. Each group can inherit the default channel, use a dedicated staff channel or stay in the dashboard only.

## Run with Lavalink Rust

Use Docker Compose 2.24.4+ and a bot application from the [Discord Developer Portal](https://discord.com/developers/applications). Install the bot with the `bot` and `applications.commands` scopes. Grant **View Audit Log** for administrative events, **Connect** and **Speak** for music, and enable **Server Members Intent** for member events and welcomes.

```sh
git clone https://github.com/thinnguyendev/discord-bot.git
cd discord-bot
cp .env.example .env
```

Edit `.env` before starting. Replace every placeholder in [`.env.example`](.env.example).

| Setting | What to supply |
| --- | --- |
| `DISCORD_TOKEN`, `DISCORD_APPLICATION_ID` | Credentials for the same application. Set `DISCORD_COMMAND_GUILD_ID` to register commands in one test server instead of globally. |
| `POSTGRES_PASSWORD`, `DATABASE_URL` | Use the same password in both. URL-encode special characters in the connection string. |
| `SESSION_SECRET`, `LAVALINK_PASSWORD` | Generate separate random values. Keep the session secret stable across upgrades. |
| `ADMIN_BOOTSTRAP_USERNAME`, `ADMIN_BOOTSTRAP_PASSWORD` | First admin account, used only when the database has no admin. |

> **Before starting** `APP_MODE=all` and `bot` replace the application's registered commands in the selected scope. Never run two instances with the same bot token. Use `APP_MODE=web` with a separate database to preview the dashboard without connecting to Discord. All modes apply migrations.

```sh
docker compose --env-file .env -f deploy/compose.yml -f deploy/compose.lavalink-rust.yml up -d --build
curl --retry 10 --retry-connrefused --retry-delay 2 -fsS http://127.0.0.1:3817/api/healthz
```

Open [the local dashboard](http://127.0.0.1:3817/dashboard). Use an HTTPS reverse proxy for remote access. See [deployment and backups](deploy/README.md).

### Verify playback

1. Wait for `botReady: true` in the health response with `APP_MODE=all`. This checks Discord readiness. Check the Lavalink connection separately in the music dashboard.
2. Join a voice channel and run `/play query:lofi`. Add a second track and use `/queue` to check the order. Listen for the transition when the first song ends.
3. If search works but playback requires sign-in, configure `YOUTUBE_CLIENT_ID` and `YOUTUBE_CLIENT_SECRET` for a compatible device client. Run the Compose command again, open **Settings → YouTube** and authorize the code with Google. Consider a separate account because Google requests YouTube management access. Some videos may still be unavailable.

### How the audio services connect

The [Compose override](deploy/compose.lavalink-rust.yml) builds [Lavalink Rust at c45121a](https://github.com/thinnguyendev/Lavalink-Rust/commit/c45121aa8251e8130322574837bbcad6b567a779) with native YouTube support. Keep `LAVALINK_URL=http://lavalink:2333` on the private Compose network. The [music client](src/music.rs) opens `/v4/websocket`. After the node signals readiness, the [OAuth handler](src/oauth.rs) restores the encrypted account from PostgreSQL through authenticated `POST /youtube`.

| Symptom | What to check |
| --- | --- |
| Discord is ready but Lavalink is offline | Check the node logs, service address and shared `LAVALINK_PASSWORD`. |
| WebSocket connected but OAuth restore fails | A `404` on `POST /youtube` indicates a missing route. Check the node revision and proxy path. A successful update returns `204`. |
| Tracks load but the channel is silent | Check the bot’s voice channel, server mute state, **Connect** and **Speak** permissions. |

Use both Compose files in the same order for subsequent commands. Using [compose.yml](deploy/compose.yml) alone selects Java Lavalink 4.2.2, youtube-source and yt-cipher. Keep the TV client enabled on Java. Never log OAuth request bodies.

## Architecture

[Axum and Tokio](src/main.rs) serve the embedded React 19/TypeScript interface and admin API. [Twilight](src/discord.rs) handles Discord events. [The music client](src/music.rs) controls a separate Lavalink 4 node. SQLx stores settings, queues, schedules and logs in PostgreSQL 16. Node.js and Bun are build tools only; [the Go build](Dockerfile.go) is retained for rollback.

Admin sign-in uses bcrypt, signed sessions, HttpOnly cookies, origin checks and login rate limiting. Back up PostgreSQL and `SESSION_SECRET` securely before upgrading.

## Operational notes

- Keep `runtime/` writable by UID 1000 to retain the system log. Existing Go and Node JSONL logs are imported on startup.
- Queues are persisted in PostgreSQL. Recent sessions (under 24 hours) rejoin if listeners are present; otherwise use `/resume`.
- Scheduled messages use PostgreSQL and do not require Upstash. Sending a Discord message and recording its database status cannot be one atomic transaction: a process crash after Discord receives a message but before the database commits may cause a duplicate. Row locking prevents two workers from sending concurrently under normal conditions.

## Development

Use stable Rust, Bun 1.3.14, and Node.js 22.12+ for the frontend build. Docker handles these build dependencies automatically.

```sh
cd frontend
bun install --frozen-lockfile
bun run verify
cd ..
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked
```

To run PostgreSQL integration tests, use a disposable database named `discord_rust_test` on `127.0.0.1`. Set `TEST_DATABASE_URL` and test-only `ADMIN_BOOTSTRAP_USERNAME` and `ADMIN_BOOTSTRAP_PASSWORD`, then run `cargo test --locked -- --include-ignored`. The integration suite writes fixtures, changes test settings and uses mock Discord/Lavalink endpoints.

`APP_MODE=all|web|bot` controls which components run. Management APIs require authentication; `/api/healthz` returns only basic status without guild or voice information.

## License and trademarks

Copyright © 2026 Lepus. Original project materials are available under the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE), based on [the-shop/mitnc](https://github.com/the-shop/mitnc). This is a **source-available** license, not standard MIT. Section 2 excludes Anthropic, PBC and the other parties defined there. Third-party materials retain their respective licenses.

Discord Control is an independent project. It is not affiliated with, sponsored by, endorsed by or officially supported by Discord Inc., Google LLC or any other brand owner mentioned here. All trademarks belong to their respective owners. See [trademarks and third-party notices](NOTICE.md).
