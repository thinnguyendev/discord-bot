FROM node:22-bookworm-slim AS frontend
RUN npm install -g bun@1.3.14
WORKDIR /build/frontend
COPY frontend/package.json frontend/bun.lock ./
COPY frontend/shared/cli-ui/package.json shared/cli-ui/package.json
RUN bun install --frozen-lockfile
COPY frontend ./
RUN bun run build

FROM rust:bookworm AS rust
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo build --release --locked -j 3
COPY src src
COPY migrations migrations
COPY --from=frontend /build/web web
COPY frontend/src/services/catalog.json frontend/src/services/catalog.json
RUN touch src/main.rs && cargo build --release --locked -j 3

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates wget tzdata && apt-get clean
WORKDIR /app
RUN mkdir runtime && chown 1000:1000 runtime
COPY --from=rust /build/target/release/discord-control /app/discord-control
COPY LICENSE NOTICE.md ./
COPY frontend/shared/cli-ui/LICENSE ./frontend/shared/cli-ui/LICENSE
USER 1000:1000
EXPOSE 3000
CMD ["/app/discord-control"]
