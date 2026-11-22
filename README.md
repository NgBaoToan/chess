# CaroAI

[![CI](https://github.com/NgBaoToan/caro/actions/workflows/ci.yml/badge.svg)](https://github.com/NgBaoToan/caro/actions/workflows/ci.yml)
![Java 21](https://img.shields.io/badge/Java-21-orange?logo=openjdk)
![Tests](https://img.shields.io/badge/tests-101%20Java%20%2B%2016%20JS-brightgreen)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

**English** · [Tiếng Việt](README.vi.md)

**CaroAI** is a Caro (Gomoku) game written in **Java 21** with a search-based AI opponent. It ships two front ends — a **Swing desktop app** and a **browser version** — that share the same rules engine and AI.

The focus of the project is the AI: Minimax with alpha-beta pruning and iterative deepening, Zobrist hashing and a transposition table, all kept separate from the UI and covered by tests.

<p align="center">
  <img src="docs/images/gameplay.gif" alt="Playing CaroAI in the browser: the player follows hints and wins against the AI" width="720">
</p>

<p align="center">
  <img src="docs/images/web-dark.png" alt="Web version, dark theme, mid-game with the advantage bar" width="49%">
  <img src="docs/images/web-light-win.png" alt="Web version, light theme, winning line highlighted" width="49%">
</p>

## Contents

- [Features](#features)
- [Quick start](#quick-start)
- [Architecture](#architecture)
- [The AI](#the-ai)
- [Testing](#testing)
- [Deployment](#deployment)
- [Roadmap](#roadmap)
- [License](#license)

## Features

- **50 × 50 board** with a movable view (drag, WASD, or arrow keys).
- **Play vs. AI** at three levels (Easy, Medium, Hard) or **two players on one device**.
- **Rules:** X moves first; five or more in a row (horizontal, vertical, or diagonal) wins, even if both ends are blocked.
- Undo, move hints, and an **advantage bar** that estimates which side is ahead.
- Light/dark themes, four piece styles, and a sound toggle.
- Web version only: zoom, **save/load games as JSON**, and **autosave** that restores the game after a page reload.

| Feature | Desktop | Web |
|---|:---:|:---:|
| Play vs. AI (3 levels) | ✅ | ✅ |
| Two players on one device | ✅ | ✅ |
| Undo, hint, new game | ✅ | ✅ |
| Move the board view | ✅ | ✅ |
| Zoom in/out | ❌ | ✅ |
| Light/dark theme, 4 piece styles | ✅ | ✅ |
| Sound on/off | ✅ | ✅ |
| X/O advantage bar | ✅ | ✅ |
| Save/load game as JSON | ❌ | ✅ |
| Autosave and restore on reload | ❌ | ✅ |

The hint only highlights a suggested cell; it never plays for you. The advantage bar reflects a position evaluation, not a calibrated win probability.

## Quick start

Requirements: **JDK 21** and **Maven** (Node.js 18+ only if you want to run the JavaScript tests).

```sh
# Build and run all tests
mvn verify

# Desktop app (needs a graphical environment)
java -jar target/caroai.jar

# Web version → open http://127.0.0.1:8088
java -Djava.awt.headless=true -cp target/caroai.jar caroai.web.WebServer
```

On Windows, `./run-web.ps1` builds the project and starts the web server.

With Docker instead of a local JDK:

```sh
docker build -t caroai .
docker run --rm -p 8088:8088 caroai
```

JavaScript tests:

```sh
node --test src/test/web/*.test.cjs
```

## Architecture

```
src/main/java/caroai/
├── Board, Move, Coord, Player, MoveHistory   # game state and rules
├── GameEngine                                # turns, win detection, undo
├── AI, SearchState, TranspositionTable       # search
├── Evaluator, Pattern, PositionEvaluation    # position scoring
├── GameFrame, BoardPanel, MenuPanel, ...     # Swing desktop UI
└── web/WebServer, web/WebGame                # JDK HTTP server + JSON API
src/main/resources/web/                       # HTML, CSS, Canvas front end
```

| Layer | Technology | Role |
|---|---|---|
| Language | Java 21 | Engine, AI, desktop UI, and web backend |
| Desktop UI | Swing, Graphics2D | Board rendering, effects, and controls |
| Web UI | HTML, CSS, JavaScript, Canvas | Board rendering; mouse, keyboard, and touch input |
| Web backend | JDK `HttpServer` | Serves the UI, replays move history, answers move/hint requests |
| AI | Minimax, alpha-beta, iterative deepening | Move search within a depth and time budget |
| Search speed-ups | Zobrist hashing, transposition table, evaluation cache | Reuse work across transpositions |
| Persistence (web) | JSON, `localStorage` | Export/import games and autosave |
| Build | Maven | Compile, test, package the JAR |
| Testing | JUnit 5, AssertJ, Node.js test runner, JaCoCo | Java/JS tests and coverage |
| Deployment | Dockerfile, Render Blueprint | Container build and hosting config |

The engine and AI do not depend on any UI. The desktop app calls them directly. The browser sends its settings and the move history to the server, which **replays and validates the whole history** before computing the game state, so the server never trusts a win/loss result reported by the client.

## The AI

1. **Tactical checks first:** play an immediate win, or block the opponent's immediate win, before any deep search.
2. **Minimax with alpha-beta pruning** and **iterative deepening**: search deeper one ply at a time and keep the best move from the last completed depth when the time budget runs out.
3. **Zobrist hashing + transposition table** and an evaluation cache to avoid re-searching positions reached by different move orders.
4. **Cancellable search:** undoing a move, starting a new game, or leaving the game stops the search immediately.

| Level | Typical max depth | Time budget |
|---|---:|---:|
| Easy | 2 ply | 250 ms |
| Medium | 4 ply | 700 ms |
| Hard | 7 ply | 850 ms |

The actual depth depends on the position and the time left; threat search can extend it. The budget covers the search only, not the whole HTTP round trip. See the [benchmark report](bench/REPORT.md) (Vietnamese) for measurements and how to reproduce them.

## Testing

Results from the test run on **17 November 2026**:

- **101 Java tests** and **16 JavaScript tests** passing.
- Desktop play-through with `java.awt.Robot`: **24 checks**, including undo during the win animation.
- Chrome browser tests: **31 flows** — playing, JSON save/load, autosave, offline handling, and emulated touch.
- Live HTTP tests: **42 scenarios** — malformed input, many independent games, and the concurrent-request limit.

Every push and pull request runs `mvn verify` and the Node.js tests on GitHub Actions. Scope, evidence, and known limits are in the [test report](docs/TEST_REPORT-2026-11-17.md) (Vietnamese).

## Deployment

The repository includes a `Dockerfile` and a `render.yaml` Blueprint (Docker web service with a `/healthz` health check).

[![Deploy to Render](https://render.com/images/deploy-to-render-button.svg)](https://render.com/deploy?repo=https://github.com/NgBaoToan/caro)

Step-by-step guides (Vietnamese): [Render / Docker](docs/WEB_DEPLOY.md) · [GitHub Release with downloadable builds](docs/RELEASE.md).

## Roadmap

| Area | Status | Next step |
|---|---|---|
| Public website | Dockerfile and Render config ready; not yet deployed | Deploy, verify HTTPS and cold start |
| Multi-user load | Independent games and a burst of 12 requests tested | Sustained load test; measure memory and latency |
| Browser/device support | Chrome and emulated touch tested | Firefox, Safari, and real touch devices |
| AI strength | Timing benchmark and tactical positions tested | Larger position suite; self-play rating |

Planned, not yet implemented:

- Online rooms for two players on different devices.
- Player accounts, saved game history, and a leaderboard.
- Alternative rule sets, such as "blocked at both ends does not win".

## License

[MIT](LICENSE) © Nguyen Bao Toan ([@NgBaoToan](https://github.com/NgBaoToan))
