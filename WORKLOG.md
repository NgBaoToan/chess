# Nhật ký công việc — chuyển Caro sang Cờ vua

Ngày làm: 21–22/12/2026, trên nhánh git `chess` (đã merge vào `main` và push lên GitHub).

## 1. Yêu cầu

Chuyển dự án từ cờ Caro (Java) sang **cờ vua**, dùng công nghệ tốt nhất hiện tại, kể cả
**Rust**; hoàn thiện tối đa và ghi lại những gì đã làm vào file `.md` này.

## 2. Công cụ đã cài trên máy

| Công cụ | Cách cài | Ghi chú |
|---|---|---|
| Rust (rustup, stable) | `winget install Rustlang.Rustup` | Máy chưa có MSVC Build Tools nên đặt mặc định toolchain `stable-x86_64-pc-windows-gnu` |
| Target `wasm32-unknown-unknown` | `rustup target add` | để build WebAssembly |
| `wasm-bindgen-cli` 0.2.130 | `cargo install` | phải trùng phiên bản với crate `wasm-bindgen` |
| Node.js 26 | `winget install OpenJS.NodeJS` | nằm ở `C:\Program Files\nodejs` |

Không có Docker, Maven, `wasm-opt` trên máy → Dockerfile và workflow CI **chưa chạy thử
được tại máy**, chỉ kiểm tra trên GitHub Actions (xem mục 8).

## 3. Kiến trúc mới

```
crates/
  chess-core/    thư viện cờ vua thuần Rust, không phụ thuộc, cấm unsafe
  chess-uci/     engine dòng lệnh chuẩn UCI (file chạy `chess`)
  chess-wasm/    bindings WebAssembly cho trình duyệt
  chess-server/  máy chủ HTTP axum: phục vụ web + API /api/bestmove
web/             giao diện Vite 8 + TypeScript 7, không framework
scripts/build-wasm.mjs   build WASM + sinh bindings
```

Toàn bộ mã Java cũ (Caro: `pom.xml`, `src/`, `bench/`, script cũ, tài liệu cũ) đã được xoá
bằng `git rm`; lịch sử vẫn còn trong git ở nhánh `main`.

## 4. Engine (chess-core)

- **Bàn cờ:** bitboard + mảng ô; bảng tấn công tính lúc biên dịch (`const fn`), không cần
  khởi tạo khi chạy — hợp với WASM.
- **Sinh nước:** giả hợp lệ + lọc hợp lệ; kiểm chứng bằng **perft** chuẩn (vị trí đầu tới
  độ sâu 5–6, Kiwipete, vị trí 3–6 và bản đối xứng). perft 6 = 119.060.324 trong 4,5 s
  (~26 triệu nút/giây).
- **Ký hiệu:** FEN (có kiểm tra hợp lệ), SAN, UCI, PGN nhập/xuất; luật hoà: lặp ba lần,
  50 nước, không đủ quân.
- **Tìm kiếm:** iterative deepening, PVS, aspiration windows, bảng chuyển vị (Zobrist),
  null move, LMR, reverse futility, futility, LMP, IIR, mở rộng khi chiếu, mate distance
  pruning, killer/history, SEE chính xác, quiescence với delta pruning. Đồng hồ trừu tượng
  để chạy được cả native lẫn WASM.
- **Đánh giá:** bảng PeSTO chuyển pha trung/tàn cuộc, độ cơ động, cặp tượng, cấu trúc tốt
  (tốt thông, cô lập, chồng), xe cột mở, che chắn vua, mop-up khi thắng tàn cuộc, giảm điểm
  tàn cuộc dễ hoà.
- **Cấp độ 1–10:** cấp 1–6 chấm điểm mọi nước gốc bằng tìm kiếm nông rồi cộng nhiễu
  (không bao giờ bỏ lỡ nước chiếu hết); cấp 7–10 tìm kiếm đầy đủ 0,25–3 giây.
- **Khai cuộc:** ~90 biến khai cuộc có mã ECO, vừa để hiển thị tên khai cuộc vừa làm sách
  khai cuộc cho máy.

### Kết quả thi đấu giữa các cấp

Chạy `cargo run --release -p chess-core --example levels -- A B 10` (10 ván, khai cuộc
ngẫu nhiên từ sách, đổi màu luân phiên):

| Cặp đấu | Kết quả (cấp thấp hơn) |
|---|---|
| Cấp 1 – cấp 3 | 0/10 (cấp 3 thắng cả 10) |
| Cấp 3 – cấp 5 | 0/10 |
| Cấp 5 – cấp 7 | 0/10 |
| Cấp 6 – cấp 8 | 0/8 (cấp 8 thắng cả 8) |

→ Cấp độ được sắp xếp đúng thứ tự độ mạnh.

## 5. Engine UCI (chess-uci)

Hỗ trợ `uci`, `isready`, `ucinewgame`, `setoption Hash / Clear Hash`, `position`,
`go depth/movetime/nodes/wtime/btime/winc/binc/movestogo/infinite/perft`, `stop`, `quit`,
cùng lệnh tiện ích `d`, `eval`, `perft`, `bench`. Dùng được trong Arena, Cute Chess, BanksiaGUI…
Ví dụ: độ sâu 14 trong 0,7 s sau 1.e4 e5.

## 6. Giao diện web (web/)

- Engine chạy trong **Web Worker** (WASM ~223 KB, 85 KB gzip) nên giao diện không bị đứng;
  huỷ suy nghĩ bằng cách kết thúc worker.
- Chơi với máy (chọn màu, cấp 1–10) hoặc hai người; đồng hồ (bullet → classical, có cộng giờ).
- Kéo-thả hoặc bấm để đi, chọn quân phong cấp, mũi tên/đánh dấu bằng chuột phải,
  lật bàn cờ, gợi ý nước đi, đi lại, xin hoà, đầu hàng.
- Thanh đánh giá + đường đi chính (PV) từ engine phân tích, tên khai cuộc, quân bị bắt
  và chênh lệch vật chất, danh sách nước đi có thể bấm để xem lại.
- Nhập/xuất **PGN** và **FEN**, sao chép, tải file.
- Bộ quân SVG tự vẽ (không dùng tài sản có bản quyền), âm thanh tổng hợp bằng Web Audio,
  giao diện sáng/tối, nhiều màu bàn cờ, song ngữ **Việt/Anh**.
- Tự lưu ván đang chơi (localStorage, có kiểm tra dữ liệu hỏng), **PWA** chơi offline.
- Bố cục đáp ứng cho điện thoại.

## 7. Máy chủ (chess-server)

axum 0.8 + tokio: `/healthz`, `/api/version`, `POST /api/bestmove` (giới hạn thời gian,
độ sâu, số luồng engine đồng thời, trả 503 khi bận), phục vụ `web/dist` với header bảo mật
(CSP chặt, `nosniff`, `X-Frame-Options: DENY`), nén, cache dài cho `/assets/`.

## 8. Kiểm thử và kết quả

| Kiểm tra | Kết quả |
|---|---|
| `cargo test --workspace --release` | 59 test đều qua (perft, chiến thuật, SEE, PGN, API…) |
| `cargo clippy --workspace --all-targets -- -D warnings` | sạch |
| `cargo fmt --check` | sạch |
| `npx vitest run` (web) | 45 test đều qua, gồm test dùng WASM thật |
| `npx tsc --noEmit`, `npm run build` | sạch |
| Thử tay trong trình duyệt | nước đi click/kéo-thả, phong cấp, hoà thiếu quân, nhập PGN (ván Opera, Immortal), xem lại ván, gợi ý, chơi quân đen có đồng hồ 3+2, hết giờ, tự khôi phục sau tải lại, chủ đề tối, tiếng Việt, khổ điện thoại |
| chess-server chạy thật | `/healthz` OK, `/api/bestmove` trả Nc6, web chạy dưới CSP không lỗi console |

Lần chạy đầu trên GitHub Actions: build + smoke test Docker và phần web đều qua; test Rust
hỏng một lần do lỗi trong test API (đã sửa, xem bên dưới). Bước đăng GitHub Pages ban đầu
lỗi 404 vì Pages chưa được bật, sau đó đã bật. Workflow Release **chưa chạy thử** (chỉ chạy khi đẩy tag).

### Lỗi đã phát hiện và sửa trong quá trình làm

- SEE trả sai (320 thay vì 220) do cắt tỉa sớm → dùng thuật toán swap chính xác.
- Lệnh `bench` của UCI chỉ tìm 1024 nút vì cờ `stop` còn bật → đặt lại trước khi chạy.
- Nhãn "nước sách" cũ còn hiện sau khi nhập PGN; bảng engine vẫn phân tích khi ván đã kết thúc.
- Quân đen bị bắt gần như vô hình ở giao diện tối → thêm viền sáng.
- Trên điện thoại, cuộn danh sách nước đi làm cuộn cả trang → chỉ cuộn trong khung.
- Logic khôi phục ván / hiển thị hộp kết quả sau khi tải lại trang.
- Worker của nút Gợi ý không được giải phóng khi lỗi → luôn giải phóng trong `finally`.
- Test API lúc qua lúc hỏng (21/659 lần) vì các test song song ghi đè cùng một `index.html`
  → chỉ tạo thư mục thử nghiệm một lần.

## 9. Triển khai

- **GitHub Pages:** workflow `pages.yml` build và đăng `web/dist` khi push lên `main`
  (đã bật; địa chỉ: <https://ngbaotoan.github.io/chess/>).
- **Docker / Render:** `Dockerfile` nhiều tầng, `render.yaml` sẵn sàng.
- **Release:** đẩy tag `v2.0.0` → build engine + server cho Linux/Windows/macOS và file zip web.

Hướng dẫn cài đặt chi tiết: [docs/SETUP.vi.md](docs/SETUP.vi.md).

## 10. Việc còn lại cho bạn

1. Xem thử: `cd web && npm install && npm run wasm && npm run dev`.
2. Chơi bản online tại <https://ngbaotoan.github.io/chess/>.

## 11. Đợt cải thiện UX/UI (22/12/2026)

- **Bố cục:** bàn cờ và bảng bên thành một khối, cao bằng nhau, vừa khung nhìn trên máy tính. Điện thoại có
  thanh thao tác cố định ở đáy, biên bản thành dải ngang; có bố cục riêng khi xoay ngang.
- **Phân tích ván** (`web/src/review.ts`): chấm mọi thế cờ (150 ms), tìm lại 900 ms ở chỗ thế trận tụt mạnh, vẽ biểu đồ,
  đánh dấu `?!` `?` `??` và nêu nước tốt hơn. Đây là tìm kiếm ngắn nên kết quả có thể xê dịch giữa các lần chạy.
- **Công bằng khi chơi với máy:** nước tốt nhất được ẩn tới khi người chơi bấm hiện.
- **Bàn phím và trình đọc màn hình:** chơi được bằng phím mũi tên + Enter, ô cờ có tên đầy đủ, nước đi được đọc lên.
- **Hộp thoại:** chọn thời gian bằng ô bấm, xác nhận xin thua/hòa trong app, nút Đấu lại, bấm ra ngoài để đóng.
- **Cảm ứng:** quân đang kéo được phóng to và nhấc lên khỏi ngón tay.
- **Lỗi đã sửa:** bấm Esc sau khi từng bấm "Bắt đầu" làm mất ván đang chơi; Enter trong ô FEN lại thành "Hủy"; bấm N để
  phong Mã mở hộp "Ván mới"; giao diện tối nháy sáng lúc tải.

## 12. Tài khoản và cơ sở dữ liệu (22/12/2026)

- **Máy chủ:** `db.rs` (SQLite nhúng, có đánh số phiên bản cấu trúc bảng) và `accounts.rs` (đăng ký, đăng nhập, đồng bộ, lịch sử ván).
- **Bảo mật:** Argon2id, cookie `HttpOnly` + `SameSite=Lax`, chỉ lưu bản băm của mã phiên, giới hạn đoán mật khẩu, không để
  service worker lưu `/api/`.
- **Web:** qua `chess-server` thì phải đăng nhập mới chơi được; trên trang tĩnh (GitHub Pages) vẫn chơi như cũ, không có tài khoản.
- **Mất mạng:** người đã đăng nhập vẫn chơi tiếp; ván xong được giữ lại và gửi lên khi có mạng. Ván dở mới hơn được ưu tiên.
- **Biên dịch:** SQLite cần trình biên dịch C (`gcc` với toolchain GNU, Build Tools với MSVC).

## 13. Xem lại ván (22/12/2026)

- Bỏ thanh đánh giá cạnh bàn cờ. Khi ván kết thúc, hoặc khi mở ván từ mục Tài khoản, phần **Xem lại ván** tự mở và phân tích.
- Thanh tỉ lệ thắng và biểu đồ dùng chung một công thức (`winChance`), nên luôn khớp nhau ở nước đang xem.

## 14. Quản lý tài khoản (22/12/2026)

- Đổi mật khẩu, tạo mã khôi phục mới và xóa tài khoản, đều phải nhập lại mật khẩu hiện tại.
- Quên mật khẩu: dùng mã khôi phục 100 bit, chỉ hiện một lần, mỗi mã dùng được một lần; máy chủ chỉ lưu bản băm.
- Giới hạn 10 tài khoản mới mỗi giờ cho một địa chỉ (`CLIENT_IP_HEADER` khi đứng sau proxy).
- Cơ sở dữ liệu cũ tự nâng cấp khi khởi động; tài khoản cũ chưa có mã thì tạo trong **Quản lý tài khoản**.

## 15. Luyện tập và Thách thức (22/12/2026)

- Hai thẻ mới trong bảng **Ván mới**; luật và dữ liệu ở `web/src/training.ts`, `GameSetup.kind` phân biệt loại ván.
- **Luyện tập**: chấm thế cờ trước và sau nước đi (600 ms mỗi lần, tìm lại 900 ms trước khi báo lỗi); máy chỉ đi khi chấm xong.
- **Lỗi của bạn**: sai lầm trong ván đấu với máy đã phân tích xong thành thế cờ để luyện, giữ tối đa 60 thế.
- **Thách thức**: thắng được lưu ngay, sao "ít sai lầm" cộng sau khi phân tích xong. Cầm Trắng ở cấp lẻ, Đen ở cấp chẵn.
- Tiến độ nằm trong trạng thái đồng bộ của tài khoản; khi gộp hai thiết bị luôn giữ kết quả tốt nhất.

## 16. Hướng phát triển tiếp

- Tìm kiếm đa luồng trong trình duyệt (cần header cross-origin isolation).
- Đánh giá NNUE huấn luyện từ tự chơi.
- Chơi online hai thiết bị, câu đố, Chess960, đóng gói desktop (Tauri).
