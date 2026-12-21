# Discord Control

[![Giấy phép: MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-red.svg)](LICENSE)

[English](README.md) · **Tiếng Việt** · [Trang chủ](https://bot.thinnguyen.com) · [Danh sách lệnh](frontend/src/services/catalog.json) · [Lavalink Rust](https://github.com/thinnguyendev/Lavalink-Rust)

Discord Control giúp bạn phát nhạc, quản lý thành viên và theo dõi hoạt động trên nhiều máy chủ Discord. Bot viết bằng Rust, tích hợp trang quản trị React và dùng [Lavalink Rust](https://github.com/thinnguyendev/Lavalink-Rust) để xử lý âm thanh. Bạn có thể mở playlist bằng `/play`, đổi thứ tự bài trên web và dùng `/resume` để tiếp tục hàng chờ đã lưu.

[![Trang chủ Discord Control với trình phát nhạc minh họa](docs/discord-control.jpg)](https://bot.thinnguyen.com)

## Chức năng

| Nhóm | Lệnh trên Discord | Trên trang quản trị |
| --- | --- | --- |
| Âm nhạc | `/play`, `/search`, `/queue`, `/seek`, `/loop` | Đổi thứ tự bài, chỉnh âm lượng, xem lịch sử và kiểm tra kết nối. |
| Quản trị | `/warn`, `/warnings`, `/timeout`, `/kick`, `/ban` | Tra cứu lý do xử lý và giới hạn lệnh dành cho chủ bot. |
| Cộng đồng | `/announce`, `/poll`, `/giveaway`, `/members` | Hẹn giờ gửi một lần, hằng ngày hoặc hằng tuần. Đặt lời chào, phòng thoại tạm và kênh đếm thành viên. |
| Trò chơi và XP | `/daily`, `/hunt`, `/rank`, `/top`, `/roll`, `/coin`, `/rps` | Phân quyền dùng lệnh. Điểm và XP được tính riêng cho từng máy chủ. |

Bot và trang chủ dùng chung [danh mục 39 lệnh](frontend/src/services/catalog.json). Khi xử lý vi phạm, bot kiểm tra cả quyền Discord lẫn thứ bậc vai trò.

### Tra cứu nhật ký

Ví dụ, để tìm người đã đổi quyền một kênh hôm qua, vào **Nhật ký → Lọc nâng cao**, nhập ID kênh rồi chọn cùng một ngày cho hai mốc thời gian. Bộ lọc dùng giờ Việt Nam (GMT+7). Nếu Discord cung cấp đủ dữ liệu, bạn sẽ thấy người thực hiện, lý do và giá trị trước/sau.

Trong **Máy chủ → Gửi log chi tiết lên Discord → Kênh nhận theo nhóm sự kiện**, bạn có thể tách nhật ký xử lý vi phạm, thành viên, tin nhắn, thoại, kênh và các sự kiện khác. Mỗi nhóm có thể dùng kênh mặc định, gửi vào kênh riêng của quản trị viên hoặc chỉ lưu trên web.

## Chạy bot với Lavalink Rust

Cài Docker Compose 2.24.4+ và tạo ứng dụng trong [Discord Developer Portal](https://discord.com/developers/applications). Mời bot với hai phạm vi `bot` và `applications.commands`. Cấp **View Audit Log** để xem thay đổi quản trị, **Connect** và **Speak** để phát nhạc. Bật **Server Members Intent** để nhận sự kiện thành viên và gửi lời chào.

```sh
git clone https://github.com/thinnguyendev/discord-bot.git
cd discord-bot
cp .env.example .env
```

Mở `.env` và thay các giá trị mẫu trong [`.env.example`](.env.example) trước khi chạy.

| Biến | Cách điền |
| --- | --- |
| `DISCORD_TOKEN`, `DISCORD_APPLICATION_ID` | Dùng token và ID của cùng một ứng dụng. Đặt `DISCORD_COMMAND_GUILD_ID` nếu chỉ muốn đăng ký lệnh trong một máy chủ thử nghiệm. |
| `POSTGRES_PASSWORD`, `DATABASE_URL` | Dùng cùng mật khẩu ở cả hai nơi. Mã hóa các ký tự đặc biệt theo chuẩn URL trong chuỗi kết nối. |
| `SESSION_SECRET`, `LAVALINK_PASSWORD` | Tạo hai giá trị ngẫu nhiên khác nhau. Giữ nguyên `SESSION_SECRET` khi nâng cấp. |
| `ADMIN_BOOTSTRAP_USERNAME`, `ADMIN_BOOTSTRAP_PASSWORD` | Tài khoản quản trị đầu tiên. Chỉ dùng khi cơ sở dữ liệu chưa có quản trị viên. |

> **Trước khi chạy** `APP_MODE=all` và `bot` sẽ thay danh sách lệnh trong phạm vi đã chọn. Không chạy hai bản với cùng token. Nếu chỉ muốn xem thử giao diện, dùng `APP_MODE=web` với cơ sở dữ liệu riêng. Cả ba chế độ đều tự cập nhật cấu trúc cơ sở dữ liệu khi khởi động.

```sh
docker compose --env-file .env -f deploy/compose.yml -f deploy/compose.lavalink-rust.yml up -d --build
curl --retry 10 --retry-connrefused --retry-delay 2 -fsS http://127.0.0.1:3817/api/healthz
```

Mở [trang quản trị](http://127.0.0.1:3817/dashboard). Nếu cần truy cập từ xa, đặt reverse proxy HTTPS trước cổng này. Xem [hướng dẫn triển khai và sao lưu](deploy/README.md).

### Kiểm tra phát nhạc

1. Với `APP_MODE=all`, chờ API trả về `botReady: true`. Trạng thái này cho biết bot đã sẵn sàng trên Discord. Vào trang quản lý nhạc để kiểm tra riêng kết nối Lavalink.
2. Vào kênh thoại và dùng `/play query:lofi`. Thêm bài thứ hai, kiểm tra thứ tự bằng `/queue` rồi nghe thử lúc chuyển bài.
3. Nếu tìm thấy bài nhưng YouTube yêu cầu đăng nhập khi phát, cấu hình `YOUTUBE_CLIENT_ID` và `YOUTUBE_CLIENT_SECRET` cho ứng dụng hỗ trợ đăng nhập bằng mã thiết bị. Chạy lại lệnh Compose, vào **Cài đặt → YouTube** và xác nhận mã trên Google. Nên dùng tài khoản riêng vì Google yêu cầu quyền quản lý YouTube. Một số video vẫn có thể bị giới hạn.

### Bot kết nối với Lavalink như thế nào?

[Cấu hình Compose bổ sung](deploy/compose.lavalink-rust.yml) dựng [Lavalink Rust tại commit c45121a](https://github.com/thinnguyendev/Lavalink-Rust/commit/c45121aa8251e8130322574837bbcad6b567a779) có sẵn trình phát YouTube. Giữ `LAVALINK_URL=http://lavalink:2333` trong mạng nội bộ Compose. [Bot](src/music.rs) kết nối qua `/v4/websocket`. Khi Lavalink báo sẵn sàng, [mô-đun OAuth](src/oauth.rs) giải mã token đã lưu trong PostgreSQL và gửi yêu cầu `POST /youtube` có xác thực để khôi phục tài khoản.

| Hiện tượng | Cách kiểm tra |
| --- | --- |
| Discord sẵn sàng nhưng Lavalink mất kết nối | Xem nhật ký Lavalink, địa chỉ dịch vụ và mật khẩu chung `LAVALINK_PASSWORD`. |
| WebSocket đã kết nối nhưng không khôi phục được OAuth | Nếu `POST /youtube` trả về `404`, kiểm tra phiên bản Lavalink và đường dẫn qua proxy. Khi thành công, máy chủ trả về `204`. |
| Tải được bài nhưng không nghe thấy tiếng | Kiểm tra bot đã vào đúng kênh thoại, có bị tắt mic trên máy chủ hay thiếu quyền **Connect** và **Speak** hay không. |

Luôn dùng cả hai tệp Compose theo đúng thứ tự trên khi vận hành bản Rust. Nếu chỉ dùng [compose.yml](deploy/compose.yml), hệ thống sẽ chạy Lavalink Java 4.2.2 cùng youtube-source và yt-cipher. Với bản Java, hãy bật client TV. Tắt ghi nội dung yêu cầu OAuth vào nhật ký.

## Kiến trúc

[Axum và Tokio](src/main.rs) phục vụ API quản trị và giao diện React 19/TypeScript nhúng trong chương trình Rust. [Twilight](src/discord.rs) nhận sự kiện Discord. [Trình điều khiển nhạc](src/music.rs) kết nối tới Lavalink 4 chạy riêng. SQLx lưu cấu hình, hàng chờ, lịch gửi và nhật ký trong PostgreSQL 16. Node.js và Bun chỉ cần khi build. [Bản Go](Dockerfile.go) được giữ để dự phòng.

Trang quản trị dùng bcrypt, phiên đăng nhập có chữ ký, cookie HttpOnly, kiểm tra nguồn yêu cầu và giới hạn số lần đăng nhập sai. Sao lưu PostgreSQL và cất giữ `SESSION_SECRET` an toàn trước khi nâng cấp.

## Lưu ý vận hành

- `runtime/system.log.jsonl` của bản Node và `runtime/go-system.log.jsonl` được đọc để hiển thị lịch sử. Giữ volume runtime khi nâng cấp.
- Rust ghi vào `runtime/rust-system.log.jsonl`. Thư mục này cần cho phép UID 1000 ghi.
- Hàng chờ lưu trong PostgreSQL. Phiên gần nhất dưới 24 giờ sẽ tự nối khi còn người nghe trong kênh, nếu không dùng `/resume`.
- Bật Server Members Intent trong Developer Portal để nhận sự kiện thành viên. Cấp View Audit Log để nhận thay đổi quản trị. Bot không yêu cầu Message Content Intent, không lưu nội dung tin nhắn đã sửa hoặc xóa. Discord không luôn gửi danh tính người xóa; không suy đoán từ thời điểm gần nhau.
- `/warn` ghi cảnh cáo trong nhật ký, không tự phạt. `/warnings` chỉ xem cảnh cáo còn trong thời hạn lưu log. XP tăng 10 điểm tối đa một lần/phút cho tin nhắn thường. `/daily` tính ngày theo giờ Việt Nam. Bốc thăm chọn một lượt đăng ký duy nhất cho mỗi tài khoản và chốt kết quả trước khi sửa tin Discord.
- Lịch gửi sử dụng PostgreSQL nên không cần Upstash. Việc gửi tin nhắn ra Discord và ghi trạng thái DB không thể là một transaction nguyên tử; nếu tiến trình chết sau khi Discord nhận tin nhưng trước khi commit, có thể gửi lặp. Khóa hàng ngăn hai worker gửi đồng thời trong điều kiện bình thường.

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

Các API quản trị yêu cầu đăng nhập. `/api/healthz` chỉ trả trạng thái cơ bản, không chứa thông tin máy chủ hoặc kênh thoại.

## Giấy phép và thương hiệu

Bản quyền © 2026 Lepus. Phần do dự án tự phát triển áp dụng [MIT + NO CLAUDE (MITNC-1.0)](LICENSE) theo mẫu của [the-shop/mitnc](https://github.com/the-shop/mitnc). Đây là giấy phép **công khai mã nguồn có điều kiện**, khác với MIT tiêu chuẩn. Mục 2 không cấp quyền cho Anthropic, PBC và các bên thuộc diện loại trừ nêu trong mục đó. Các thành phần của bên thứ ba vẫn giữ giấy phép riêng.

Discord Control là dự án độc lập, không trực thuộc, không được tài trợ, chứng thực hay hỗ trợ chính thức bởi Discord Inc., Google LLC hoặc các chủ sở hữu thương hiệu khác được nhắc đến. Mọi nhãn hiệu thuộc về chủ sở hữu tương ứng. Xem [thông báo về thương hiệu và bản quyền bên thứ ba](NOTICE.md#tiếng-việt).
