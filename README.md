# RustChess

[![CI](https://github.com/NgBaoToan/caro/actions/workflows/ci.yml/badge.svg)](https://github.com/NgBaoToan/caro/actions/workflows/ci.yml)
![Rust](https://img.shields.io/badge/Rust-2024_edition-b7410e?logo=rust)
![WebAssembly](https://img.shields.io/badge/WebAssembly-engine_in_the_browser-654ff0?logo=webassembly)
![TypeScript](https://img.shields.io/badge/TypeScript-Vite-3178c6?logo=typescript)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

**English** · [Tiếng Việt](README.vi.md)

**RustChess** is a complete chess game and engine written in **Rust**. The same engine runs
**in the browser as WebAssembly** (inside a Web Worker, so the page never freezes), as a
**UCI engine** for chess GUIs such as Cute Chess or Arena, and behind a small **HTTP API**.

> This repository used to contain *CaroAI*, a Java Gomoku game. Version 2 replaces it with
> chess; the Java code is still available in the git history (last Caro commit: `89f4531`).

<p align="center">
  <img src="docs/images/web-light.jpg" alt="Playing against the engine, light theme, with a hint arrow and live analysis" width="62%">
  <img src="docs/images/web-mobile.jpg" alt="Phone layout, blue board" width="25%">
</p>
<p align="center">
  <img src="docs/images/web-dark.jpg" alt="Dark theme reviewing the Immortal Game; the engine sees mate in 2" width="62%">
</p>

## Features

**Play**
- Against the computer at **10 levels** (from beginner to a 3-second full-strength search), as White, Black or a random colour.
- **Two players** on one device, or **watch the computer play itself**.
- Optional **chess clocks** (1+0 up to 30+0, with increments), with time-out rules (a lone king cannot win on time).
- Start from **any position** (FEN).

**Rules** — all of them: castling, en passant, under-promotion, check/checkmate, stalemate,
**threefold repetition**, the **fifty-move rule** and **insufficient material**. Draw offers and resignation.

**Analysis**
- **Evaluation bar** and live engine line (depth, score, principal variation in SAN).
- **Hints** drawn as arrows; right-click to draw your own arrows and circles.
- Move list with **review** (click a move, ← → Home End), opening names (**ECO**) for ~90 popular lines.
- **PGN** import/export (comments, variations and NAGs are tolerated) and **FEN** import/export.

**Interface**
- Click-to-move and **drag-and-drop** (mouse, pen and touch), legal-move dots, last-move and check highlights, smooth animations, promotion picker.
- Light/dark/system theme, four board colours, an **original SVG piece set**, synthesised sound effects (no audio files).
- **Vietnamese and English**, keyboard shortcuts, screen-reader labels for squares.
- **Autosave**: reload the page and the game (and clocks) come back.
- **Installable PWA** that works **offline**.

## Quick start

Requirements: [Rust](https://rustup.rs) (stable) with the `wasm32-unknown-unknown` target,
[`wasm-bindgen-cli`](https://crates.io/crates/wasm-bindgen-cli) **0.2.130**, and Node.js 20.19+.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked

cd web
npm install
npm run dev        # builds the engine to WASM, then serves http://localhost:5173
npm run build      # production build in web/dist
```

Serve the production build with the Rust server (also exposes the engine API):

```sh
cargo run --release -p chess-server     # http://127.0.0.1:8080  (HOST, PORT, DIST_DIR)
```

Use the engine from a chess GUI, or from the command line:

```sh
cargo build --release -p chess-uci      # → target/release/rustchess(.exe)
./target/release/rustchess bench
./target/release/rustchess perft 6
```

Or with Docker (no local toolchain needed):

```sh
docker build -t rustchess .
docker run --rm -p 8080:8080 rustchess
```

## Architecture

```
crates/
├── chess-core     # the engine: no dependencies, compiles to native and WASM
│   ├── types, bitboard, zobrist        # squares, moves, compile-time attack tables, hashing
│   ├── position, movegen               # board state, FEN, make-move, legal move generation
│   ├── notation, game, opening         # SAN/UCI, game history + draw rules + PGN, ECO names/book
│   └── eval, search, tt, skill         # evaluation, alpha-beta search, hash table, levels
├── chess-uci      # `rustchess` UCI engine binary (perft, bench, eval commands)
├── chess-wasm     # wasm-bindgen API: ChessGame (rules) + think() (search)
└── chess-server   # axum: static hosting + /api/bestmove + /healthz
web/                # Vite + TypeScript front end (no UI framework)
├── src/main.ts             # app controller: game flow, clocks, dialogs, persistence
├── src/board.ts            # board view: drag/drop, arrows, promotion, animation
├── src/engine.ts           # WASM loading + cancellable Web Worker client
├── src/engine.worker.ts    # runs the search off the main thread
└── tests/                  # Vitest, including tests against the real WASM binary
```

| Layer | Technology |
|---|---|
| Engine | Rust 2024 edition, 100% safe Rust (`#![forbid(unsafe_code)]`), zero dependencies |
| Browser engine | WebAssembly via `wasm-bindgen`, running in a module Web Worker |
| Front end | TypeScript, Vite, native `<dialog>`, Pointer Events, Web Audio, CSS container queries |
| Offline | Web App Manifest + Service Worker |
| Server | axum + tokio + tower-http (gzip/brotli, strict CSP, immutable asset caching) |
| Tests | `cargo test` (perft suites, tactics, API), Vitest |
| CI/CD | GitHub Actions: fmt, clippy `-D warnings`, tests, WASM + web build, Docker smoke test, GitHub Pages deploy, tagged releases |

The **rules live only in Rust**. The browser asks the WASM `ChessGame` for the legal moves,
SAN, game state and PGN, and the UI rebuilds the game from the list of moves, so the UI can
never get out of sync with the rules.

## The engine

- **Board:** bitboards plus a mailbox; sliding attacks from compile-time ray tables
  (no start-up initialisation, ideal for WASM). Copy-make move application.
- **Move generation:** pseudo-legal generation + legality check, verified against the
  standard **perft** suites (start position to depth 5–6, *Kiwipete*, and positions 3–6).
  About **26 million nodes/s** in perft on a laptop.
- **Search:** iterative deepening, **principal variation search** with **aspiration windows**,
  **transposition table** (Zobrist hashing), **null-move pruning**, **late move reductions**,
  reverse futility, futility and late-move pruning, internal iterative reduction,
  **check extensions**, mate-distance pruning, **killer** and **history** heuristics,
  **SEE** for move ordering and pruning, and a **quiescence search** with delta pruning.
  Repetitions and the fifty-move rule are detected inside the search.
- **Evaluation:** tapered middlegame/endgame **PeSTO** piece-square tables, mobility,
  bishop pair, passed/isolated/doubled pawns, rooks on open files, king shelter,
  a mop-up term for won endings and scaling of drawish endings.
- **Levels 1–6** score every root move with a shallow search and add random noise
  (never missing a forced mate); **levels 7–10** run the full search for 0.25–3 s.

| | Native (release) | Browser (WASM) |
|---|---:|---:|
| Search speed | ~1.2–1.4 M nodes/s | ~0.9 M nodes/s |
| Example | depth 14 in 0.7 s after 1. e4 e5 | depth 16 in 1.7 s from the start position |

Measured on the development laptop (Windows 11); numbers vary by machine.

The levels really are ordered: in 10-game matches from random book openings
(`cargo run --release -p chess-core --example levels -- 1 3 10`), each higher level beat
the lower one **10–0** (level 3 over 1, 5 over 3, 7 over 5), and level 8 beat level 6 **8–0**.

### HTTP API

```sh
curl -X POST http://127.0.0.1:8080/api/bestmove -H 'content-type: application/json' \
  -d '{"moves":["e2e4","e7e5","g1f3"],"movetime_ms":300}'
# {"bestmove":"b8c6","san":"Nc6","score_cp":35,"mate":null,"depth":11,...}
```

Fields: `fen` (optional start position), `moves` (UCI), `movetime_ms` (≤ 3000) or `depth`
(≤ 20) or `level` (1–10), `seed`. Requests run on a blocking pool with a concurrency limit;
when all engine slots are busy the server answers `503`.

## Testing

```sh
cargo test --workspace --release   # 59 Rust tests: perft suites, tactics, PGN, API …
cd web && npx vitest run           # 39 front-end tests, incl. the real WASM build
```

Everything above, plus `cargo fmt --check`, `cargo clippy -D warnings`, a TypeScript
type-check, the production bundle and a Docker smoke test, runs on every push in GitHub Actions.
The UI was also checked by hand in a browser (desktop and phone sizes): click and drag moves,
promotion, the clocks, PGN import, reviewing moves, themes and languages, autosave.

## Deployment

- **GitHub Pages:** the `Deploy web app to GitHub Pages` workflow publishes `web/dist` on every
  push to `main` (enable *Settings → Pages → Source: GitHub Actions* once). The app is fully
  static and works from any sub-path.
- **Docker / Render:** `Dockerfile` builds everything and runs `chess-server`; `render.yaml`
  is a ready Render blueprint with a `/healthz` check.
- **Releases:** pushing a tag like `v2.0.0` builds the UCI engine and server for Linux,
  Windows and macOS plus a zip of the web app, and attaches them to a GitHub Release.

## Roadmap

- Multi-threaded search in the browser (SharedArrayBuffer needs cross-origin isolation headers).
- NNUE evaluation trained on self-play.
- Online play between two devices; puzzles; Chess960.
- Desktop app wrapper (Tauri).

## Work log

A detailed log (in Vietnamese) of how the project was converted from Caro to chess is in
[WORKLOG.md](WORKLOG.md).

## License

[MIT](LICENSE) © Nguyen Bao Toan ([@NgBaoToan](https://github.com/NgBaoToan)).
The PeSTO piece-square values are by Ronald Friederich (published on the Chess Programming Wiki).
The piece set and icons were drawn for this project.
