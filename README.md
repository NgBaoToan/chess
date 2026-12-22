<div align="center">

<img src="web/public/icon.svg" alt="" width="88" height="88">

# Chess

**A complete chess game with its own engine, written from scratch in Rust.**<br>
Runs entirely in your browser through WebAssembly, as a UCI engine, or behind an HTTP API.

[![CI](https://github.com/NgBaoToan/chess/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/NgBaoToan/chess/actions/workflows/ci.yml)
[![Rust 2024](https://img.shields.io/badge/Rust-2024_edition-b7410e?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![WebAssembly](https://img.shields.io/badge/WebAssembly-654ff0?logo=webassembly&logoColor=white)](https://webassembly.org)
[![TypeScript](https://img.shields.io/badge/TypeScript-3178c6?logo=typescript&logoColor=white)](https://www.typescriptlang.org)
[![License: MIT](https://img.shields.io/badge/license-MIT-2ea44f)](LICENSE)

**English** · [Tiếng Việt](README.vi.md)

### [▶ Play in your browser](https://ngbaotoan.github.io/chess/)

[Features](#features) · [Quick start](#quick-start) · [Architecture](#architecture) · [Engine](#engine) · [HTTP API](#http-api) · [Deployment](#deployment)

</div>

<p align="center">
  <img src="docs/images/light-en.jpg" alt="A game against the computer, with a hint arrow" width="68%">
  <img src="docs/images/mobile-en.jpg" alt="Phone layout, playing Black" width="24%">
</p>

## Highlights

- **Accounts when you host it.** The server requires sign-up and keeps settings and games in SQLite, in sync across devices.
- **One engine, three targets.** The same Rust crate powers the browser app, the UCI binary and the web server.
- **No server required to play.** On a static host such as GitHub Pages there are no accounts. The search runs in a Web Worker on your device, and the app works offline once loaded.
- **Safe and small.** The engine crate has no dependencies and forbids `unsafe`; the WASM file is about 85 KB gzipped.
- **Tested.** Move generation matches the standard perft counts, and the front-end tests run against the real WASM build.

## Features

| Area | What you get |
|---|---|
| **Game modes** | Play the computer (10 levels), two players on one device, or computer vs computer |
| **Rules** | Castling, en passant, promotion, stalemate, threefold repetition, fifty-move rule, insufficient material |
| **Clocks** | Seven time controls from 1+0 to 30+0, some with increment, or unlimited |
| **Practice** | A coach checks each of your moves and stops you after a mistake, to take it back or see a better move; practise the positions you got wrong in earlier games; four basic endgames |
| **Challenge** | Ten levels, each unlocked by beating the one before, without hints or take-backs; up to three stars per level, for winning, winning within 40 moves and making at most one mistake |
| **Analysis** | Live engine score and best line (hidden until you ask while playing the computer), hint arrows, about 90 named opening lines (ECO) |
| **Review** | Opens by itself when a game ends: win-rate bar for each position, graph of the whole game, marked inaccuracies, mistakes and blunders, and the better move; click any move to revisit it; draw your own arrows and circles with the right mouse button |
| **Import / export** | PGN and FEN, both ways |
| **Interface** | Drag-and-drop, click-to-move or full keyboard play, light and dark themes, four board colours, sounds, phone layout |
| **Convenience** | English by default, Vietnamese in the settings, automatic saving, accounts with game history (on `chess-server`), installable as an app (PWA), offline play |

<p align="center">
  <img src="docs/images/dark-en.jpg" alt="Dark theme, reviewing the Immortal Game with its win-rate bar, graph and marked mistakes" width="72%">
</p>

<details>
<summary><b>Keyboard shortcuts</b></summary>

| Key | Action |
|---|---|
| <kbd>←</kbd> <kbd>→</kbd> | Previous / next move |
| <kbd>Home</kbd> <kbd>End</kbd> | Start of the game / latest position |
| <kbd>H</kbd> | Hint |
| <kbd>F</kbd> | Flip the board |
| <kbd>N</kbd> | New game |
| <kbd>Ctrl</kbd> + <kbd>Z</kbd> | Take back |
| <kbd>Tab</kbd> to the board, arrows, <kbd>Enter</kbd> | Choose a piece and its destination |

</details>

## Quick start

### With Docker

```sh
git clone https://github.com/NgBaoToan/chess.git
cd chess
docker build -t chess .
docker run --rm -p 8080:8080 -v chess-data:/data chess
```

Open <http://localhost:8080>.

### From source

You need [Rust](https://rustup.rs) (stable) and [Node.js](https://nodejs.org) 20.19 or newer.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked

cd web
npm install
npm run dev
```

Open <http://localhost:5173>. `npm run dev` compiles the engine to WebAssembly first. To work on accounts,
also run `cargo run -p chess-server`; the dev server passes `/api` on to it.

<details>
<summary><b>Production build and Rust server</b></summary>

```sh
cd web && npm run build && cd ..
cargo run --release -p chess-server
```

The server listens on <http://127.0.0.1:8080> and reads these environment variables:

| Variable | Default | Purpose |
|---|---|---|
| `HOST` | `127.0.0.1` | Address to listen on |
| `PORT` | `8080` | Port |
| `DIST_DIR` | `web/dist` | Folder with the built web app |
| `DATABASE_PATH` | `data/chess.db` | SQLite file with accounts and games; created if missing |
| `CLIENT_IP_HEADER` | none | Header in which your reverse proxy passes on the visitor's address, such as `X-Real-IP`; used to limit new accounts |
| `ENGINE_CONCURRENCY` | CPU count | Number of searches allowed at once |

</details>

<details>
<summary><b>UCI engine for chess GUIs</b></summary>

```sh
cargo build --release -p chess-uci
```

Add `target/release/chess` (`chess.exe` on Windows) as a UCI engine in Cute Chess, Arena or another GUI.
It also has command-line tools:

```sh
./target/release/chess bench
./target/release/chess perft 6
```

</details>

## Architecture

```mermaid
flowchart LR
    core["<b>chess-core</b><br/>rules, search, evaluation"]
    core --> wasm["<b>chess-wasm</b><br/>WebAssembly bindings"]
    core --> uci["<b>chess-uci</b><br/>UCI engine"]
    core --> server["<b>chess-server</b><br/>HTTP server"]
    wasm --> web["<b>web</b><br/>TypeScript interface"]
    uci --> gui["Chess GUIs"]
    server --> api["API clients"]
```

| Path | Role | Built with |
|---|---|---|
| [`crates/chess-core`](crates/chess-core) | Rules, notation, openings, search and evaluation | Rust, no dependencies |
| [`crates/chess-wasm`](crates/chess-wasm) | Browser bindings | wasm-bindgen |
| [`crates/chess-uci`](crates/chess-uci) | Command-line UCI engine | Rust |
| [`crates/chess-server`](crates/chess-server) | Static hosting, accounts and best-move API | axum, tokio, SQLite |
| [`web`](web) | User interface | TypeScript, Vite, no UI framework |

The rules exist only in Rust. The interface asks the WASM module for legal moves, notation and game
state, so it cannot disagree with the engine about what is legal.

## Engine

| Part | Techniques |
|---|---|
| **Board** | Bitboards, attack tables built at compile time, Zobrist hashing |
| **Search** | Iterative deepening, principal variation search, aspiration windows, transposition table, quiescence search |
| **Pruning** | Null move, late move reductions, futility and reverse futility, static exchange evaluation |
| **Move ordering** | Hash move, captures by exchange value, killer moves, history |
| **Evaluation** | Tapered PeSTO tables, mobility, pawn structure, bishop pair, open files, king safety |

### Performance

Measured on the development laptop (Windows 11, one thread). Your numbers will differ.

| Measurement | Result |
|---|---:|
| Move generation (perft 6, 119,060,324 positions) | about 26 million/s |
| Search, native | 1.2–1.4 million nodes/s |
| Search, browser | about 0.9 million nodes/s |

### Levels

Levels 1–6 search only a few moves ahead and add some randomness. Levels 7–10 search at full strength for
0.25 to 3 seconds per move. In short matches from random openings, the higher level won every game:

| Match | Score |
|---|:---:|
| Level 3 vs level 1 | 10–0 |
| Level 5 vs level 3 | 10–0 |
| Level 7 vs level 5 | 10–0 |
| Level 8 vs level 6 | 8–0 |

Reproduce a match with `cargo run --release -p chess-core --example levels -- 1 3 10`.
The engine has not been given an Elo rating.

## HTTP API

```sh
curl -X POST http://127.0.0.1:8080/api/bestmove \
  -H 'content-type: application/json' \
  -d '{"moves":["e2e4","e7e5","g1f3"],"movetime_ms":300}'
```

| Field | Type | Description |
|---|---|---|
| `fen` | string | Starting position; the standard one if omitted |
| `moves` | string[] | Moves played so far, in UCI notation |
| `movetime_ms` | number | Thinking time, up to 3000 |
| `depth` | number | Search depth, up to 20 |
| `level` | number | Playing level, 1–10 |
| `seed` | number | Makes the randomness of the lower levels repeatable |

The response includes `bestmove`, `san`, `score_cp`, `mate` and `depth`. The server answers `503` when all
engine slots are busy. `GET /healthz` is available for health checks.

### Accounts

| Endpoint | Purpose |
|---|---|
| `POST /api/auth/register`, `/login`, `/logout` | Take `username` and `password` as JSON; the session is an `HttpOnly` cookie valid for 30 days |
| `POST /api/auth/password`, `/recovery-code`, `/delete` | Change the password, get a new recovery code, or delete the account with all its data; each asks for the current `password` |
| `POST /api/auth/recover` | Sets a `new_password` from `username` and recovery `code` |
| `GET /api/auth/me` | The signed-in user, or `null` |
| `GET`, `PUT /api/state` | Settings and the unfinished game |
| `GET /api/games`, `PUT /api/games/{id}` | Finished games; the server replays each one before storing it and keeps the latest 1000 |

Passwords are hashed with Argon2id, and only a hash of each session token is stored. After 10 wrong passwords, sign-in
for that name pauses for 10 minutes. No email address is collected: a recovery code, shown once at sign-up, is the only
way to reset a forgotten password. Changing or resetting the password signs out all other devices.

Each address can create 10 accounts per hour. Behind a reverse proxy every visitor appears to come from the proxy and
shares that limit, so set `CLIENT_IP_HEADER`, but only to a header that the proxy itself always sets.

Put the server behind HTTPS: the cookie is marked `Secure` when the proxy sends `X-Forwarded-Proto: https`.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --release

cd web
npm run typecheck
npm test
```

GitHub Actions runs the same checks on every push to `main`, then builds the Docker image and tests that it responds.

## Deployment

| Target | How |
|---|---|
| **GitHub Pages** | Every push to `main` publishes the app, without accounts. In a fork, first choose *Settings → Pages → Source: GitHub Actions* |
| **Render** | Create a Blueprint from [`render.yaml`](render.yaml). The free plan loses accounts on every restart; see the note in the file |
| **Any container host** | Use the [`Dockerfile`](Dockerfile); the container listens on port 8080. Mount a volume at `/data` to keep accounts |
| **GitHub Releases** | Push a tag such as `v2.0.0` to build binaries for Linux, Windows and macOS, plus the web app |

## Roadmap

- [ ] Multi-threaded search in the browser
- [ ] NNUE evaluation trained on self-play
- [ ] Online play between two devices
- [ ] Puzzles and Chess960
- [ ] Desktop app

## History

This repository began as *CaroAI*, a Gomoku game in Java. Version 2 replaced it with chess; the old code
remains in the git history up to commit `89f4531`. The conversion is described in the
[work log](WORKLOG.md) (in Vietnamese).

## License

Released under the [MIT License](LICENSE) © Nguyen Bao Toan ([@NgBaoToan](https://github.com/NgBaoToan)).

The piece set and icon were drawn for this project. The PeSTO evaluation tables are by Ronald Friederich,
as published on the Chess Programming Wiki.
