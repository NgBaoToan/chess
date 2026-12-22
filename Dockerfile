# syntax=docker/dockerfile:1
# Multi-stage build: Rust (server, UCI engine, WASM) → Node (web app) → slim runtime.

FROM rust:1-bookworm AS rust
RUN rustup target add wasm32-unknown-unknown \
 && cargo install wasm-bindgen-cli --version 0.2.130 --locked
WORKDIR /src
COPY Cargo.toml Cargo.lock rustfmt.toml ./
COPY crates ./crates
RUN cargo build --release --locked -p chess-server -p chess-uci \
 && cargo build --release --locked -p chess-wasm --target wasm32-unknown-unknown \
 && mkdir -p web/src/wasm \
 && wasm-bindgen --target web --out-dir web/src/wasm --out-name chess_wasm \
    target/wasm32-unknown-unknown/release/chess_wasm.wasm

FROM node:22-bookworm-slim AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY web ./
COPY --from=rust /src/web/src/wasm ./src/wasm
RUN npx tsc --noEmit && npx vitest run && npx vite build

FROM debian:bookworm-slim
WORKDIR /app
COPY --from=rust /src/target/release/chess-server /app/chess-server
COPY --from=rust /src/target/release/chess /app/chess
COPY --from=web /src/web/dist /app/web/dist
# Accounts and games live in /data: mount a volume there to keep them.
RUN install -d -o 10001 -g 10001 /data
ENV HOST=0.0.0.0 PORT=8080 DIST_DIR=/app/web/dist DATABASE_PATH=/data/chess.db
VOLUME /data
EXPOSE 8080
USER 10001:10001
CMD ["/app/chess-server"]
