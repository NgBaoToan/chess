# Cài đặt môi trường phát triển (Windows)

Hướng dẫn này lặp lại đúng các bước đã dùng để dựng dự án trên máy Windows 11.

## 1. Cài công cụ

```powershell
winget install --id Rustlang.Rustup -e
winget install --id OpenJS.NodeJS.LTS -e
```

Mở lại terminal để PATH được cập nhật, rồi:

```powershell
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
```

### Không có Visual Studio Build Tools?

Toolchain mặc định của Rust trên Windows (`msvc`) cần trình liên kết của Visual Studio. Nếu máy chưa có
"Desktop development with C++", dùng toolchain GNU (tự mang theo trình liên kết):

```powershell
rustup default stable-x86_64-pc-windows-gnu
```

Riêng `chess-server` có SQLite viết bằng C nên cần thêm `gcc` (MinGW-w64) trong PATH, ví dụ:

```powershell
winget install --id BrechtSanders.WinLibs.POSIX.UCRT -e
```

Phần WebAssembly không cần trình liên kết nào nên không bị ảnh hưởng.

### Tùy chọn: thu nhỏ tệp WASM

Nếu cài [binaryen](https://github.com/WebAssembly/binaryen) (có lệnh `wasm-opt`), script `scripts/build-wasm.mjs`
sẽ tự tối ưu kích thước tệp `.wasm`. Không có cũng không sao.

## 2. Chạy

```powershell
cd web
npm install
npm run dev
```

Mở http://localhost:5173.

## 3. Kiểm thử

```powershell
cargo test --workspace --release
cargo clippy --workspace --all-targets -- -D warnings
cd web; npx tsc --noEmit; npx vitest run
```

## 4. Dùng engine với phần mềm cờ

1. `cargo build --release -p chess-uci`
2. Trong Cute Chess / Arena / BanksiaGUI, thêm engine mới, trỏ tới `target\release\chess.exe`, giao thức **UCI**.
3. Tùy chọn hỗ trợ: `Hash` (MB), `Clear Hash`. Lệnh thêm khi gõ tay: `d` (in bàn cờ), `eval`, `perft N`, `bench`.
