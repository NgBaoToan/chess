/// <reference lib="webworker" />
// Runs the Rust search engine off the main thread so the UI never freezes.

import init, { think, resetEngine } from './wasm/chess_wasm.js';
import type { ThinkRequest } from './types';

type Inbound =
  | { type: 'think'; id: number; req: ThinkRequest }
  | { type: 'reset' };

const ready = init();

self.onmessage = async (ev: MessageEvent<Inbound>) => {
  const msg = ev.data;
  await ready;
  if (msg.type === 'reset') {
    resetEngine();
    return;
  }
  if (msg.type === 'think') {
    const { id, req } = msg;
    try {
      const json = think(
        req.startFen,
        req.moves,
        req.level,
        req.movetimeMs,
        req.seed,
        req.useBook,
        (info: string) => postMessage({ type: 'info', id, info: JSON.parse(info) }),
      );
      postMessage({ type: 'result', id, result: JSON.parse(json) });
    } catch (e) {
      postMessage({ type: 'error', id, error: String(e instanceof Error ? e.message : e) });
    }
  }
};
