# Discord Control — Rust

English | [Tiếng Việt](README.vi.md)

The default Docker build runs one Rust executable for Axum, the Twilight Discord Gateway, SQLx, scheduling and the Lavalink client. It embeds the existing React 19/TypeScript Pulse UI and SQL migrations. `Dockerfile.go` retains the previous implementation for comparison and rollback. Never run both implementations against the same bot token. The migration is not an instruction to remove third-party bots.

Node.js, Next.js, Prisma, and Redis are not required at runtime. PostgreSQL stores application data, and Lavalink provides audio playback as a separate Java service.

## Features

- Admin authentication with bcrypt, HMAC-signed sessions, HttpOnly/SameSite cookies, origin checks, and login rate limiting.
- Password changes under Settings → Account, with the current password required and other sessions revoked.
- A dashboard showing Discord and Lavalink status, memory, uptime, and live data.
- Per-guild bot controls, log mirror channels, and volume from 0–200%.
- Searchable, paginated audit logs for channel changes and voice joins, leaves, and moves.
- 39 slash commands, including moderation, announcements, polls, giveaways, member counts, XP and games. The registration and UI share `frontend/src/services/catalog.json`.
- Gateway audit entries, permission and role changes, voice state changes and message event metadata. Detailed mirroring, reaction logs, welcome messages, voice lobbies and counter updates are opt-in per guild.
- YouTube playback, playlists, and search through Lavalink, with track selection, player controls, and a paginated queue.
- A public homepage and YouTube account linking under Settings → YouTube.
- Per-command access for everyone or the owner; player controls require the user to be in the same voice channel.
- Presence based on the current track or a GMT+7 schedule.
- One-time, daily, and weekly messages stored in PostgreSQL, polled every 15 seconds using `FOR UPDATE SKIP LOCKED`, with a five-minute retry after failures.
- Automatic Lavalink reconnection and session resume; automatic playback stops after three consecutive failures while keeping the remaining queue.

## Deployment

Docker and Docker Compose are required. See [deploy/README.md](deploy/README.md) for details.

```sh
cp .env.example .env
# Fill in .env, including the bootstrap admin credentials for a new database.
docker compose --env-file .env -f deploy/compose.yml up -d --build
```

The panel binds to `127.0.0.1:3817`. Configure an HTTPS reverse proxy to forward requests to this port.

New databases are initialized from the SQL files embedded in `migrations/`. Existing databases from the Node version retain their tables, accounts, bcrypt hashes, HMAC sessions, guild settings, command policies, schedules, and logs. Keep `SESSION_SECRET` unchanged to preserve sessions and decrypt the linked YouTube credentials.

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
