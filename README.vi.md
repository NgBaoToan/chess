# RustChess

[English](README.md) · **Tiếng Việt**

**RustChess** là trò chơi cờ vua hoàn chỉnh kèm engine viết bằng **Rust**. Cùng một engine chạy
**ngay trong trình duyệt dưới dạng WebAssembly** (trong Web Worker nên giao diện không bao giờ bị đơ),
làm **engine UCI** cho các phần mềm cờ như Cute Chess hay Arena, và phía sau một **HTTP API** nhỏ.

> Kho mã này trước đây là *CaroAI* — game cờ caro viết bằng Java. Phiên bản 2 chuyển hẳn sang cờ vua;
> mã Java vẫn còn trong lịch sử git (commit caro cuối cùng: `89f4531`).

<p align="center">
  <img src="docs/images/web-light.jpg" alt="Chơi với máy, giao diện sáng, mũi tên gợi ý và phân tích trực tiếp" width="62%">
  <img src="docs/images/web-mobile.jpg" alt="Giao diện điện thoại, bàn cờ xanh dương" width="25%">
</p>
<p align="center">
  <img src="docs/images/web-dark.jpg" alt="Giao diện tối, xem lại Ván cờ bất tử; engine thấy chiếu hết sau 2 nước" width="62%">
</p>

## Tính năng

**Chơi**
- Đấu với máy ở **10 cấp độ** (từ mới tập tới tìm kiếm toàn lực 3 giây), cầm Trắng, Đen hoặc ngẫu nhiên.
- **Hai người** trên cùng một máy, hoặc **xem máy tự đấu với máy**.
- **Đồng hồ** tùy chọn (1+0 đến 30+0, có cộng giờ), xử lý hết giờ đúng luật (chỉ còn vua thì không thể thắng do đối phương hết giờ).
- Bắt đầu từ **bất kỳ thế cờ nào** (FEN).

**Luật** — đầy đủ: nhập thành, bắt tốt qua đường, phong cấp (cả phong dưới Hậu), chiếu/chiếu hết, hết nước đi (pat),
**lặp lại ba lần**, **luật 50 nước**, **không đủ quân chiếu hết**. Cầu hòa và xin thua.

**Phân tích**
- **Thanh đánh giá** và dòng phân tích trực tiếp của engine (độ sâu, điểm, biến chính dạng SAN).
- **Gợi ý** dạng mũi tên; chuột phải để tự vẽ mũi tên và khoanh ô.
- Biên bản nước đi có **xem lại** (bấm vào nước, ← → Home End), tên khai cuộc (**mã ECO**) cho khoảng 90 thế phổ biến.
- **Nhập/xuất PGN** (chịu được chú thích, nhánh biến, NAG) và **FEN**.

**Giao diện**
- Bấm-để-đi và **kéo-thả** (chuột, bút, cảm ứng), chấm nước đi hợp lệ, tô nước vừa đi và ô vua bị chiếu, hiệu ứng mượt, bảng chọn phong cấp.
- Giao diện sáng/tối/theo hệ thống, 4 màu bàn cờ, **bộ quân SVG tự vẽ**, âm thanh tổng hợp bằng Web Audio (không cần tệp âm thanh).
- **Tiếng Việt và tiếng Anh**, phím tắt, nhãn cho trình đọc màn hình.
- **Tự lưu**: tải lại trang là ván cờ (và đồng hồ) quay lại.
- **PWA cài được** và **chơi ngoại tuyến**.

## Chạy nhanh

Cần: [Rust](https://rustup.rs) (stable) có target `wasm32-unknown-unknown`,
[`wasm-bindgen-cli`](https://crates.io/crates/wasm-bindgen-cli) **0.2.130**, và Node.js 20.19 trở lên.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked

cd web
npm install
npm run dev        # biên dịch engine sang WASM rồi mở http://localhost:5173
npm run build      # bản production trong web/dist
```

Chạy bản production bằng server Rust (kèm API engine):

```sh
cargo run --release -p chess-server     # http://127.0.0.1:8080  (biến môi trường HOST, PORT, DIST_DIR)
```

Dùng engine trong phần mềm cờ, hoặc từ dòng lệnh:

```sh
cargo build --release -p chess-uci      # → target/release/rustchess(.exe)
./target/release/rustchess bench
./target/release/rustchess perft 6
```

Hoặc dùng Docker (không cần cài Rust/Node):

```sh
docker build -t rustchess .
docker run --rm -p 8080:8080 rustchess
```

Trên Windows, xem thêm [hướng dẫn cài đặt chi tiết](docs/SETUP.vi.md).

## Kiến trúc

```
crates/
├── chess-core     # engine: không phụ thuộc thư viện nào, chạy native và WASM
├── chess-uci      # chương trình engine UCI `rustchess` (lệnh perft, bench, eval)
├── chess-wasm     # API wasm-bindgen: ChessGame (luật) + think() (tìm nước)
└── chess-server   # axum: phục vụ web tĩnh + /api/bestmove + /healthz
web/                # giao diện Vite + TypeScript (không dùng framework UI)
```

**Luật cờ chỉ nằm ở Rust.** Trình duyệt hỏi `ChessGame` (WASM) danh sách nước hợp lệ, SAN, trạng thái ván
và PGN; giao diện dựng lại ván từ danh sách nước đi nên không bao giờ lệch với luật.

## Engine

- **Bàn cờ:** bitboard + mảng ô; tấn công của quân trượt tính từ bảng tia dựng lúc biên dịch (không cần khởi tạo khi chạy — hợp với WASM).
- **Sinh nước đi:** kiểm chứng bằng bộ **perft** chuẩn (thế ban đầu, *Kiwipete*, thế 3–6). Khoảng **26 triệu nút/giây** khi chạy perft.
- **Tìm kiếm:** đào sâu dần, **PVS** với **cửa sổ khát vọng**, **bảng chuyển vị** (băm Zobrist), **null-move**, **LMR**,
  reverse futility / futility / late-move pruning, gia hạn khi bị chiếu, nước sát thủ (killer) và bảng lịch sử,
  **SEE** để sắp xếp và cắt tỉa, **tìm kiếm tĩnh** (quiescence). Phát hiện lặp nước và luật 50 nước ngay trong tìm kiếm.
- **Đánh giá:** bảng vị trí quân **PeSTO** pha trộn trung cuộc/tàn cuộc, độ cơ động, cặp tượng, tốt thông/cô lập/chồng,
  xe ở cột mở, che chắn vua, hệ số dồn vua khi thắng thế, giảm điểm thế tàn cuộc dễ hòa.
- **Cấp 1–6** chấm mọi nước bằng tìm kiếm nông rồi cộng nhiễu ngẫu nhiên (nhưng không bao giờ bỏ lỡ nước chiếu hết bắt buộc);
  **cấp 7–10** tìm kiếm toàn lực trong 0,25–3 giây.

## Kiểm thử

```sh
cargo test --workspace --release   # 59 test Rust: perft, chiến thuật, PGN, API …
cd web && npx vitest run           # 39 test giao diện, có test chạy thẳng bản WASM thật
```

GitHub Actions chạy tất cả những thứ trên cùng `cargo fmt --check`, `cargo clippy -D warnings`, kiểm tra kiểu TypeScript,
build production và chạy thử Docker ở mỗi lần push.

## Triển khai

- **GitHub Pages:** workflow `Deploy web app to GitHub Pages` tự đăng `web/dist` mỗi khi push lên `main`
  (bật một lần trong *Settings → Pages → Source: GitHub Actions*).
- **Docker / Render:** `Dockerfile` build toàn bộ và chạy `chess-server`; `render.yaml` là blueprint Render có kiểm tra `/healthz`.
- **Phát hành:** đẩy tag dạng `v2.0.0` sẽ build engine UCI + server cho Linux, Windows, macOS và gói web, rồi đính kèm vào GitHub Release.

Nhật ký công việc chi tiết của lần chuyển đổi này: [WORKLOG.md](WORKLOG.md).

## Giấy phép

[MIT](LICENSE) © Nguyễn Bảo Toàn ([@NgBaoToan](https://github.com/NgBaoToan)).
Giá trị bảng PeSTO của Ronald Friederich (công bố trên Chess Programming Wiki). Bộ quân cờ và biểu tượng được vẽ riêng cho dự án.
