<div align="center">

<img src="web/public/icon.svg" alt="" width="88" height="88">

# Cờ Vua

**Trò chơi cờ vua hoàn chỉnh với engine riêng, viết từ đầu bằng Rust.**<br>
Chạy trọn vẹn trong trình duyệt nhờ WebAssembly, dùng làm engine UCI, hoặc phục vụ qua HTTP API.

[![CI](https://github.com/NgBaoToan/chess/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/NgBaoToan/chess/actions/workflows/ci.yml)
[![Rust 2024](https://img.shields.io/badge/Rust-2024_edition-b7410e?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![WebAssembly](https://img.shields.io/badge/WebAssembly-654ff0?logo=webassembly&logoColor=white)](https://webassembly.org)
[![TypeScript](https://img.shields.io/badge/TypeScript-3178c6?logo=typescript&logoColor=white)](https://www.typescriptlang.org)
[![Giấy phép: MIT](https://img.shields.io/badge/license-MIT-2ea44f)](LICENSE)

[English](README.md) · **Tiếng Việt**

### [▶ Chơi ngay trên trình duyệt](https://ngbaotoan.github.io/chess/)

[Tính năng](#tính-năng) · [Chạy nhanh](#chạy-nhanh) · [Kiến trúc](#kiến-trúc) · [Engine](#engine) · [HTTP API](#http-api) · [Triển khai](#triển-khai)

</div>

<p align="center">
  <img src="docs/images/light-vi.jpg" alt="Ván đấu với máy, có mũi tên gợi ý" width="68%">
  <img src="docs/images/mobile-vi.jpg" alt="Giao diện điện thoại, cầm quân Đen" width="24%">
</p>

## Điểm nổi bật

- **Có tài khoản khi tự chạy máy chủ.** Máy chủ yêu cầu đăng ký, lưu cài đặt và ván cờ trong SQLite, đồng bộ giữa các thiết bị.
- **Một engine, ba cách dùng.** Cùng một thư viện Rust chạy bản web, engine UCI và máy chủ.
- **Chơi không cần máy chủ.** Trên trang tĩnh như GitHub Pages thì không có tài khoản. Engine chạy trong Web Worker ngay trên thiết bị; tải xong một lần là chơi được khi mất mạng.
- **An toàn và gọn nhẹ.** Thư viện engine không phụ thuộc gói ngoài và cấm `unsafe`; tệp WASM chỉ khoảng 85 KB sau khi nén gzip.
- **Được kiểm thử kỹ.** Bộ sinh nước đi khớp số liệu perft chuẩn, và test giao diện chạy trên chính bản WASM thật.

## Tính năng

| Nhóm | Chi tiết |
|---|---|
| **Chế độ chơi** | Đấu với máy (10 cấp độ), hai người trên một thiết bị, hoặc xem máy đấu với máy |
| **Luật cờ** | Nhập thành, bắt tốt qua đường, phong cấp, hết nước đi, lặp lại ba lần, luật 50 nước, không đủ quân chiếu hết |
| **Đồng hồ** | Bảy mức thời gian từ 1+0 đến 30+0, một số mức có cộng giờ, hoặc không giới hạn |
| **Luyện tập** | Huấn luyện viên xem từng nước và dừng lại khi bạn đi sai, để đi lại hoặc xem nước tốt hơn; luyện lại các thế cờ bạn từng đi sai; bốn tàn cuộc cơ bản |
| **Thách thức** | Mười cấp, thắng cấp trước mới mở cấp sau, không gợi ý, không đi lại; mỗi cấp tối đa ba sao: thắng, thắng trong 40 nước, mắc nhiều nhất một sai lầm |
| **Phân tích** | Điểm đánh giá và biến tốt nhất của máy cập nhật trực tiếp (ẩn khi đang đấu với máy, bấm để hiện), mũi tên gợi ý, khoảng 90 khai cuộc có tên (mã ECO) |
| **Xem lại ván** | Tự mở khi ván kết thúc: thanh tỉ lệ thắng ở từng thế cờ, biểu đồ cả ván, đánh dấu nước chưa chính xác, sai lầm và sai lầm nặng kèm nước tốt hơn; bấm vào nước bất kỳ để xem lại; dùng chuột phải để vẽ mũi tên và khoanh ô |
| **Nhập / xuất** | PGN và FEN, cả hai chiều |
| **Giao diện** | Kéo-thả, bấm để đi hoặc chơi hoàn toàn bằng bàn phím, nền sáng và tối, bốn màu bàn cờ, âm thanh, bố cục cho điện thoại |
| **Tiện ích** | Mặc định tiếng Anh, chọn tiếng Việt trong Cài đặt, tự động lưu ván, tài khoản kèm lịch sử ván (khi chạy `chess-server`), cài được như ứng dụng (PWA), chơi ngoại tuyến |

<p align="center">
  <img src="docs/images/dark-vi.jpg" alt="Nền tối, xem lại Ván cờ bất tử với thanh tỉ lệ thắng, biểu đồ và các sai lầm được đánh dấu" width="72%">
</p>

<details>
<summary><b>Phím tắt</b></summary>

| Phím | Chức năng |
|---|---|
| <kbd>←</kbd> <kbd>→</kbd> | Nước trước / nước sau |
| <kbd>Home</kbd> <kbd>End</kbd> | Về đầu ván / thế cờ mới nhất |
| <kbd>H</kbd> | Gợi ý |
| <kbd>F</kbd> | Lật bàn cờ |
| <kbd>N</kbd> | Ván mới |
| <kbd>Ctrl</kbd> + <kbd>Z</kbd> | Đi lại |
| <kbd>Tab</kbd> tới bàn cờ, phím mũi tên, <kbd>Enter</kbd> | Chọn quân và ô đến |

</details>

## Chạy nhanh

### Bằng Docker

```sh
git clone https://github.com/NgBaoToan/chess.git
cd chess
docker build -t chess .
docker run --rm -p 8080:8080 -v chess-data:/data chess
```

Mở <http://localhost:8080>.

### Từ mã nguồn

Cần [Rust](https://rustup.rs) (bản stable) và [Node.js](https://nodejs.org) 20.19 trở lên.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked

cd web
npm install
npm run dev
```

Mở <http://localhost:5173>. Lệnh `npm run dev` sẽ biên dịch engine sang WebAssembly trước.
Để làm việc với phần tài khoản, chạy thêm `cargo run -p chess-server`; máy chủ dev sẽ chuyển tiếp `/api` sang đó.
Nếu dùng Windows, xem thêm [hướng dẫn cài đặt chi tiết](docs/SETUP.vi.md).

<details>
<summary><b>Bản production và máy chủ Rust</b></summary>

```sh
cd web && npm run build && cd ..
cargo run --release -p chess-server
```

Máy chủ chạy tại <http://127.0.0.1:8080> và đọc các biến môi trường sau:

| Biến | Mặc định | Ý nghĩa |
|---|---|---|
| `HOST` | `127.0.0.1` | Địa chỉ lắng nghe |
| `PORT` | `8080` | Cổng |
| `DIST_DIR` | `web/dist` | Thư mục chứa bản web đã build |
| `DATABASE_PATH` | `data/chess.db` | Tệp SQLite chứa tài khoản và ván cờ; tự tạo nếu chưa có |
| `CLIENT_IP_HEADER` | không có | Header mà reverse proxy dùng để chuyển tiếp địa chỉ người truy cập, ví dụ `X-Real-IP`; dùng để giới hạn tạo tài khoản |
| `ENGINE_CONCURRENCY` | số nhân CPU | Số lượt tính nước đi được chạy cùng lúc |

</details>

<details>
<summary><b>Engine UCI cho phần mềm cờ</b></summary>

```sh
cargo build --release -p chess-uci
```

Thêm `target/release/chess` (trên Windows là `chess.exe`) làm engine UCI trong Cute Chess, Arena hoặc phần mềm khác.
Chương trình cũng có sẵn công cụ dòng lệnh:

```sh
./target/release/chess bench
./target/release/chess perft 6
```

</details>

## Kiến trúc

```mermaid
flowchart LR
    core["<b>chess-core</b><br/>luật cờ, tìm kiếm, đánh giá"]
    core --> wasm["<b>chess-wasm</b><br/>cầu nối WebAssembly"]
    core --> uci["<b>chess-uci</b><br/>engine UCI"]
    core --> server["<b>chess-server</b><br/>máy chủ HTTP"]
    wasm --> web["<b>web</b><br/>giao diện TypeScript"]
    uci --> gui["Phần mềm cờ"]
    server --> api["Ứng dụng gọi API"]
```

| Đường dẫn | Vai trò | Công nghệ |
|---|---|---|
| [`crates/chess-core`](crates/chess-core) | Luật cờ, ký hiệu, khai cuộc, tìm kiếm và đánh giá | Rust, không phụ thuộc gói ngoài |
| [`crates/chess-wasm`](crates/chess-wasm) | Cầu nối cho trình duyệt | wasm-bindgen |
| [`crates/chess-uci`](crates/chess-uci) | Engine UCI dòng lệnh | Rust |
| [`crates/chess-server`](crates/chess-server) | Phục vụ web tĩnh, tài khoản và API tìm nước đi | axum, tokio, SQLite |
| [`web`](web) | Giao diện người dùng | TypeScript, Vite, không dùng framework UI |

Luật cờ chỉ nằm ở phần Rust. Giao diện hỏi mô-đun WASM về nước đi hợp lệ, ký hiệu và trạng thái ván cờ,
nên không thể hiểu luật khác với engine.

## Engine

| Thành phần | Kỹ thuật |
|---|---|
| **Bàn cờ** | Bitboard, bảng tấn công dựng sẵn lúc biên dịch, băm Zobrist |
| **Tìm kiếm** | Đào sâu dần, principal variation search, cửa sổ khát vọng, bảng chuyển vị, tìm kiếm tĩnh (quiescence) |
| **Cắt tỉa** | Null move, late move reductions, futility và reverse futility, đánh giá trao đổi quân (SEE) |
| **Sắp xếp nước đi** | Nước từ bảng băm, nước ăn quân theo giá trị trao đổi, killer move, bảng lịch sử |
| **Đánh giá** | Bảng PeSTO chuyển dần từ trung cuộc sang tàn cuộc, độ cơ động, cấu trúc tốt, cặp tượng, cột mở, an toàn vua |

### Hiệu năng

Đo trên laptop phát triển (Windows 11, một luồng). Kết quả trên máy khác sẽ khác.

| Phép đo | Kết quả |
|---|---:|
| Sinh nước đi (perft 6, 119.060.324 thế cờ) | khoảng 26 triệu/giây |
| Tìm kiếm, bản native | 1,2–1,4 triệu nút/giây |
| Tìm kiếm, trong trình duyệt | khoảng 0,9 triệu nút/giây |

### Cấp độ

Cấp 1–6 chỉ tính trước vài nước và có thêm yếu tố ngẫu nhiên. Cấp 7–10 tính hết sức trong 0,25 đến 3 giây
mỗi nước. Trong các trận đấu ngắn với khai cuộc ngẫu nhiên, cấp cao hơn thắng tất cả các ván:

| Cặp đấu | Tỉ số |
|---|:---:|
| Cấp 3 – cấp 1 | 10–0 |
| Cấp 5 – cấp 3 | 10–0 |
| Cấp 7 – cấp 5 | 10–0 |
| Cấp 8 – cấp 6 | 8–0 |

Có thể chạy lại bằng `cargo run --release -p chess-core --example levels -- 1 3 10`.
Engine chưa được đo Elo.

## HTTP API

```sh
curl -X POST http://127.0.0.1:8080/api/bestmove \
  -H 'content-type: application/json' \
  -d '{"moves":["e2e4","e7e5","g1f3"],"movetime_ms":300}'
```

| Trường | Kiểu | Mô tả |
|---|---|---|
| `fen` | string | Thế cờ ban đầu; bỏ trống là thế cờ chuẩn |
| `moves` | string[] | Các nước đã đi, theo ký hiệu UCI |
| `movetime_ms` | number | Thời gian suy nghĩ, tối đa 3000 |
| `depth` | number | Độ sâu tìm kiếm, tối đa 20 |
| `level` | number | Cấp độ chơi, 1–10 |
| `seed` | number | Giúp yếu tố ngẫu nhiên của các cấp thấp lặp lại được |

Kết quả gồm `bestmove`, `san`, `score_cp`, `mate` và `depth`. Máy chủ trả về `503` khi mọi lượt tính đều đang bận.
Dùng `GET /healthz` để kiểm tra máy chủ còn hoạt động.

### Tài khoản

| Địa chỉ | Công dụng |
|---|---|
| `POST /api/auth/register`, `/login`, `/logout` | Nhận `username` và `password` dạng JSON; phiên đăng nhập là cookie `HttpOnly`, dùng được 30 ngày |
| `POST /api/auth/password`, `/recovery-code`, `/delete` | Đổi mật khẩu, tạo mã khôi phục mới, hoặc xóa tài khoản cùng toàn bộ dữ liệu; đều phải gửi `password` hiện tại |
| `POST /api/auth/recover` | Đặt `new_password` bằng `username` và mã khôi phục `code` |
| `GET /api/auth/me` | Người đang đăng nhập, hoặc `null` |
| `GET`, `PUT /api/state` | Cài đặt và ván đang chơi dở |
| `GET /api/games`, `PUT /api/games/{id}` | Ván đã xong; máy chủ đi lại từng nước để kiểm tra trước khi lưu, giữ 1000 ván mới nhất |

Mật khẩu được băm bằng Argon2id, và chỉ bản băm của mã phiên được lưu. Sai mật khẩu 10 lần thì tên đó phải đợi 10 phút.
Không thu thập email: mã khôi phục, chỉ hiện một lần khi đăng ký, là cách duy nhất để đặt lại mật khẩu đã quên.
Đổi hoặc đặt lại mật khẩu sẽ đăng xuất mọi thiết bị khác.

Mỗi địa chỉ được tạo 10 tài khoản mỗi giờ. Khi đứng sau reverse proxy, mọi người truy cập đều mang địa chỉ của proxy và dùng
chung giới hạn này, nên hãy đặt `CLIENT_IP_HEADER`, nhưng chỉ dùng header mà chính proxy luôn tự ghi.

Hãy đặt máy chủ sau HTTPS: cookie được đánh dấu `Secure` khi proxy gửi `X-Forwarded-Proto: https`.

## Phát triển

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --release

cd web
npm run typecheck
npm test
```

GitHub Actions chạy các bước kiểm tra này mỗi khi push lên `main`, sau đó build Docker và thử xem máy chủ có phản hồi không.

## Triển khai

| Nơi chạy | Cách làm |
|---|---|
| **GitHub Pages** | Mỗi lần push lên `main` sẽ tự đăng bản mới. Nếu fork, trước hết chọn *Settings → Pages → Source: GitHub Actions* |
| **Render** | Tạo Blueprint từ [`render.yaml`](render.yaml). Gói miễn phí sẽ mất tài khoản mỗi lần khởi động lại; xem ghi chú trong tệp |
| **Dịch vụ chạy container** | Dùng [`Dockerfile`](Dockerfile); container lắng nghe cổng 8080 |
| **GitHub Releases** | Đẩy tag như `v2.0.0` để build bản chạy cho Linux, Windows, macOS và gói web |

## Kế hoạch

- [ ] Tìm kiếm đa luồng trong trình duyệt
- [ ] Hàm đánh giá NNUE huấn luyện từ các ván tự đấu
- [ ] Chơi trực tuyến giữa hai thiết bị
- [ ] Câu đố và Chess960
- [ ] Ứng dụng desktop

## Lịch sử

Kho mã này khởi đầu là *CaroAI*, một game cờ caro viết bằng Java. Phiên bản 2 thay hoàn toàn bằng cờ vua;
mã cũ vẫn còn trong lịch sử git đến commit `89f4531`. Quá trình chuyển đổi được ghi trong
[nhật ký công việc](WORKLOG.md).

## Giấy phép

Phát hành theo [giấy phép MIT](LICENSE) © Nguyễn Bảo Toàn ([@NgBaoToan](https://github.com/NgBaoToan)).

Bộ quân cờ và biểu tượng được vẽ riêng cho dự án. Bảng đánh giá PeSTO là của Ronald Friederich,
công bố trên Chess Programming Wiki.
