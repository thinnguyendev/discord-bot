# Discord Control

[![License: MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-red.svg)](LICENSE)

**English** · [Tiếng Việt](README.vi.md) · [Live website](https://bot.thinnguyen.com) · [Command catalog](frontend/src/services/catalog.json)

Discord Control is a self-hosted Rust bot with a React dashboard. Manage a music queue, review permission changes, schedule announcements and run giveaways across Discord servers from one place.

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

## Quick start

Use Docker Compose v2 and a bot application from the [Discord Developer Portal](https://discord.com/developers/applications). Install the bot with the `bot` and `applications.commands` scopes. Grant **View Audit Log** for administrative events, **Connect** and **Speak** for music, and enable **Server Members Intent** for member events and welcomes.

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

```sh
docker compose --env-file .env -f deploy/compose.yml up -d --build
curl -fsS http://127.0.0.1:3817/api/healthz
```

Open [the local dashboard](http://127.0.0.1:3817/dashboard). Use an HTTPS reverse proxy for remote access. See [deployment and backups](deploy/README.md).

> **Before starting:** `APP_MODE=all` and `bot` replace the application's registered commands in the selected scope. Never run two instances with the same bot token. Use `APP_MODE=web` with a separate database to preview the dashboard without connecting to Discord. All modes apply migrations.

## Architecture

[Axum and Tokio](src/main.rs) serve the embedded React 19/TypeScript interface and admin API. [Twilight](src/discord.rs) handles Discord events. [The music client](src/music.rs) controls a separate Lavalink 4 node. SQLx stores settings, queues, schedules and logs in PostgreSQL 16. Node.js and Bun are build tools only; [the Go build](Dockerfile.go) is retained for rollback.

Admin sign-in uses bcrypt, signed sessions, HttpOnly cookies, origin checks and login rate limiting. Back up PostgreSQL and `SESSION_SECRET` securely before upgrading.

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

## Operational notes

- Keep `runtime/` writable by UID 1000 to retain the system log. Existing Go and Node JSONL logs are imported on startup.
- Queues are persisted in PostgreSQL. Recent sessions (under 24 hours) rejoin if listeners are present; otherwise use `/resume`.
- New YouTube device links need `YOUTUBE_CLIENT_ID` and `YOUTUBE_CLIENT_SECRET` for a compatible device client. Previously linked tokens use the original encryption format and `SESSION_SECRET`.
- Some YouTube videos require authentication. Link a Google account under Settings → YouTube using the device code. Google requests permission to manage YouTube, so consider using a separate account. OAuth does not guarantee playback of every video.
- Lavalink must enable the youtube-source `TV` client and set `logging.request.enabled: false` to prevent refresh tokens from appearing in logs. Tokens are encrypted in PostgreSQL; protect `SESSION_SECRET` and database backups.
- Compose runs yt-cipher internally to decipher YouTube audio URLs. The configuration pins a youtube-source snapshot containing the TV client fix and a tested yt-cipher image; monitor upstream updates as YouTube changes.
- Scheduled messages use PostgreSQL and do not require Upstash. Sending a Discord message and recording its database status cannot be one atomic transaction: a process crash after Discord receives a message but before the database commits may cause a duplicate. Row locking prevents two workers from sending concurrently under normal conditions.

## License and trademarks

Copyright © 2026 Nguyen Dinh Thin. Original project materials are available under the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE), based on [the-shop/mitnc](https://github.com/the-shop/mitnc). This is a **source-available** license, not standard MIT. Section 2 excludes Anthropic, PBC and the other parties defined there. Third-party materials retain their respective licenses.

Discord Control is an independent project. It is not affiliated with, sponsored by, endorsed by or officially supported by Discord Inc., Google LLC or any other brand owner mentioned here. All trademarks belong to their respective owners. See [trademarks and third-party notices](NOTICE.md).
