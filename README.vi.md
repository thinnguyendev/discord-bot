# Discord Control — Rust

[English](README.md) | Tiếng Việt

Dockerfile mặc định đóng gói API Axum, Discord Gateway (Twilight), SQLx, lịch gửi và trình điều khiển Lavalink trong một chương trình Rust. Giao diện Pulse vẫn dùng React 19, TypeScript, Vite, Motion, Zustand và `@tnvn/cli-ui`. Chương trình nhúng cả giao diện lẫn migration SQL. Bản Go được giữ riêng trong `Dockerfile.go` để đối chiếu và dự phòng. Không chạy hai bản với cùng token.

Không cần Node.js, Next.js, Prisma hoặc Redis để chạy. PostgreSQL giữ dữ liệu; Lavalink là dịch vụ phát âm thanh riêng (Java).

## Chức năng

- Admin bcrypt, phiên đăng nhập ký HMAC, cookie HttpOnly/SameSite, kiểm tra origin và giới hạn đăng nhập sai.
- Cài đặt → Tài khoản: đổi mật khẩu bằng mật khẩu hiện tại, xác nhận mật khẩu mới, thay phiên hiện tại và thu hồi mọi phiên khác.
- Dashboard trạng thái Discord, Lavalink, bộ nhớ, uptime và dữ liệu thực tế.
- Bật/tắt bot theo guild, kênh mirror logs, âm lượng 0–200%.
- Nhật ký Discord theo ID audit, người thực hiện, đối tượng, lý do và giá trị trước/sau nếu có. Có thể tìm bằng ID, tên trường và nội dung thay đổi.
- 39 lệnh dùng chung danh mục `frontend/src/services/catalog.json`: nhạc, xử lý vi phạm, thông báo, bình chọn, bốc thăm, đếm thành viên, XP và trò chơi.
- Trong Máy chủ, bật riêng lời chào, phòng thoại tạm, kênh đếm, log cảm xúc và gửi chi tiết vào kênh Discord. Các tùy chọn này mặc định tắt.
- YouTube/playlist/search qua Lavalink, menu chọn bài, nút điều khiển player, queue phân trang.
- Trang chủ công khai và luồng liên kết YouTube trong Cài đặt → YouTube.
- Phân quyền từng command cho mọi người hoặc owner; điều khiển player cần cùng voice channel.
- Presence theo bài đang phát hoặc khung giờ GMT+7.
- Lịch gửi một lần/hàng ngày/hàng tuần lưu trong PostgreSQL, polling mỗi 15 giây, khóa hàng `FOR UPDATE SKIP LOCKED`, retry sau 5 phút khi gửi lỗi.
- Tự kết nối lại Lavalink, session resume; dừng tự chuyển bài sau ba lỗi phát liên tiếp và giữ queue còn lại.

## Triển khai

Yêu cầu Docker + Docker Compose. Xem `deploy/README.md`.

```sh
cp .env.example .env
# Điền các giá trị trong .env, bao gồm bootstrap admin cho database mới.
docker compose --env-file .env -f deploy/compose.yml up -d --build
```

Panel bind vào `127.0.0.1:3817`. Reverse proxy HTTPS tới cổng này.

Database mới được khởi tạo từ SQL nhúng trong `migrations/`. Database đã có từ bản Node dùng nguyên bảng, tài khoản, bcrypt hash, session HMAC, guild settings, command policies, lịch gửi và logs. Giữ nguyên `SESSION_SECRET` để bảo toàn phiên đăng nhập và giải mã thông tin liên kết YouTube.

## Phát triển

Rust stable, Bun 1.3.14 và Node.js 22.12+ trong bước build (Docker tự xử lý):

```sh
cd frontend
bun install --frozen-lockfile
bun run verify
cd ..
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked
```

Để chạy cả bài kiểm thử PostgreSQL, tạo database dùng thử `discord_rust_test` tại `127.0.0.1`, đặt `TEST_DATABASE_URL` và hai biến `ADMIN_BOOTSTRAP_*` dùng riêng cho kiểm thử. Chạy `cargo test --locked -- --include-ignored`. Bài kiểm thử tạo dữ liệu, thay đổi cấu hình thử và mô phỏng Discord/Lavalink trên localhost.

`APP_MODE=all|web|bot` điều khiển thành phần được chạy. Các API quản trị yêu cầu đăng nhập; `/api/healthz` chỉ trả trạng thái cơ bản không chứa thông tin guild/voice.

## Lưu ý vận hành

- `runtime/system.log.jsonl` của bản Node và `runtime/go-system.log.jsonl` được đọc để hiển thị lịch sử. Giữ volume runtime khi nâng cấp.
- Rust ghi vào `runtime/rust-system.log.jsonl`. Thư mục này cần cho phép UID 1000 ghi.
- Hàng chờ lưu trong PostgreSQL. Phiên gần nhất dưới 24 giờ sẽ tự nối khi còn người nghe trong kênh, nếu không dùng `/resume`.
- Muốn liên kết tài khoản YouTube mới, đặt `YOUTUBE_CLIENT_ID` và `YOUTUBE_CLIENT_SECRET` cho client hỗ trợ thiết bị. Token đã lưu vẫn dùng `SESSION_SECRET` cũ.
- Bật Server Members Intent trong Developer Portal để nhận sự kiện thành viên. Cấp View Audit Log để nhận thay đổi quản trị. Bot không yêu cầu Message Content Intent, không lưu nội dung tin nhắn đã sửa hoặc xóa. Discord không luôn gửi danh tính người xóa; không suy đoán từ thời điểm gần nhau.
- `/warn` ghi cảnh cáo trong nhật ký, không tự phạt. `/warnings` chỉ xem cảnh cáo còn trong thời hạn lưu log. XP tăng 10 điểm tối đa một lần/phút cho tin nhắn thường. `/daily` tính ngày theo giờ Việt Nam. Bốc thăm chọn một lượt đăng ký duy nhất cho mỗi tài khoản và chốt kết quả trước khi sửa tin Discord.
- Một số video YouTube yêu cầu xác thực. Liên kết trong Cài đặt → YouTube bằng mã thiết bị và tài khoản Google; Google yêu cầu quyền quản lý YouTube, nên cân nhắc dùng tài khoản phụ. OAuth không đảm bảo phát được mọi video.
- Lavalink phải bật client `TV` của youtube-source và đặt `logging.request.enabled: false` để tránh ghi refresh token vào log. Token được mã hóa trong PostgreSQL; bảo vệ `SESSION_SECRET` và bản sao lưu database.
- Compose chạy yt-cipher nội bộ để giải mã liên kết âm thanh YouTube. Cấu hình đang ghim bản snapshot youtube-source chứa bản vá client TV và phiên bản image yt-cipher đã kiểm thử; cần theo dõi cập nhật upstream khi YouTube thay đổi.
- Lịch gửi sử dụng PostgreSQL nên không cần Upstash. Việc gửi tin nhắn ra Discord và ghi trạng thái DB không thể là một transaction nguyên tử; nếu tiến trình chết sau khi Discord nhận tin nhưng trước khi commit, có thể gửi lặp. Khóa hàng ngăn hai worker gửi đồng thời trong điều kiện bình thường.
