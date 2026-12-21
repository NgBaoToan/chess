// Main-thread access to the WASM rules engine plus a cancellable client for the
// search worker.

import init, { ChessGame, validateFen, version } from './wasm/chess_wasm.js';
import type { GameState, SearchInfo, ThinkRequest, ThinkResult } from './types';

export { ChessGame };

let initialised: Promise<unknown> | null = null;

export function loadRules(): Promise<unknown> {
  initialised ??= init();
  return initialised;
}

export function engineVersion(): string {
  return version();
}

export function checkFen(fen: string): string {
  return validateFen(fen);
}

export function buildGame(startFen: string, moves: string[]): ChessGame {
  return ChessGame.fromUciMoves(startFen, moves);
}

export function readState(game: ChessGame): GameState {
  return JSON.parse(game.state()) as GameState;
}

export class CancelledError extends Error {
  constructor() {
    super('search cancelled');
    this.name = 'CancelledError';
  }
}

interface Pending {
  id: number;
  resolve: (r: ThinkResult) => void;
  reject: (e: Error) => void;
  onInfo?: (i: SearchInfo) => void;
}

/**
 * Wraps one Web Worker. Only one search runs at a time; `cancel()` terminates
 * the worker (the only way to interrupt a synchronous WASM search) and lazily
 * starts a fresh one for the next request.
 */
export class EngineClient {
  private worker: Worker | null = null;
  private pending: Pending | null = null;
  private nextId = 1;

  private ensureWorker(): Worker {
    if (this.worker) return this.worker;
    const w = new Worker(new URL('./engine.worker.ts', import.meta.url), { type: 'module' });
    w.onmessage = (ev: MessageEvent) => {
      const msg = ev.data;
      const p = this.pending;
      if (!p || msg.id !== p.id) return;
      if (msg.type === 'info') p.onInfo?.(msg.info as SearchInfo);
      else if (msg.type === 'result') {
        this.pending = null;
        p.resolve(msg.result as ThinkResult);
      } else if (msg.type === 'error') {
        this.pending = null;
        p.reject(new Error(msg.error));
      }
    };
    w.onerror = (ev) => {
      const p = this.pending;
      this.pending = null;
      this.worker?.terminate();
      this.worker = null;
      p?.reject(new Error(ev.message || 'engine worker crashed'));
    };
    this.worker = w;
    return w;
  }

  get busy(): boolean {
    return this.pending !== null;
  }

  think(req: ThinkRequest, onInfo?: (i: SearchInfo) => void): Promise<ThinkResult> {
    this.cancel();
    const id = this.nextId++;
    return new Promise<ThinkResult>((resolve, reject) => {
      this.pending = { id, resolve, reject, onInfo };
      this.ensureWorker().postMessage({ type: 'think', id, req });
    });
  }

  /** Stops the current search, if any. Its promise rejects with CancelledError. */
  cancel(): void {
    if (!this.pending) return;
    const p = this.pending;
    this.pending = null;
    this.worker?.terminate();
    this.worker = null;
    p.reject(new CancelledError());
  }

  reset(): void {
    this.cancel();
    this.worker?.postMessage({ type: 'reset' });
  }

  dispose(): void {
    this.cancel();
    this.worker?.terminate();
    this.worker = null;
  }
}
