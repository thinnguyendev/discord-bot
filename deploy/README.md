# Docker setup

Chạy từ thư mục gốc của repo với Docker Compose 2.24.4 trở lên. Cấu hình dưới đây dùng [Lavalink Rust](https://github.com/thinnguyendev/Lavalink-Rust). Để dùng Lavalink Java, bỏ `-f deploy/compose.lavalink-rust.yml` trong mọi lệnh.

```sh
cp .env.example .env
# Điền .env. POSTGRES_PASSWORD phải khớp password trong DATABASE_URL.
# ADMIN_BOOTSTRAP_* chỉ dùng để tạo tài khoản đầu tiên.
docker compose --env-file .env -f deploy/compose.yml -f deploy/compose.lavalink-rust.yml up -d --build
```

Ứng dụng: http://127.0.0.1:3817. Chạy reverse proxy HTTPS để truy cập từ xa.

```sh
docker compose --env-file .env -f deploy/compose.yml -f deploy/compose.lavalink-rust.yml ps
docker compose --env-file .env -f deploy/compose.yml -f deploy/compose.lavalink-rust.yml logs --tail 100 app
```

Bản Rust tích hợp YouTube và nhận mật khẩu qua `LAVALINK_SERVER_PASSWORD`. Bản Java dùng `infra/lavalink/application.yml.example`. Password được lấy từ `LAVALINK_PASSWORD` qua biến môi trường của container.

Giữ volume PostgreSQL, nhật ký ứng dụng và cả volume plugin nếu dùng Java. Không chạy `down -v` nếu cần giữ dữ liệu.

Sao lưu database:

```sh
docker compose --env-file .env -f deploy/compose.yml -f deploy/compose.lavalink-rust.yml exec -T db pg_dump -U discord discord > discord-backup.sql
chmod 600 discord-backup.sql
```

Để kiểm tra sau khi khởi động, chạy `curl -fsS http://127.0.0.1:3817/api/healthz`. Với `APP_MODE=all`, chờ `runtime` là `rust` và `botReady` là `true`. Kiểm tra kết nối Lavalink riêng trên trang quản trị.
