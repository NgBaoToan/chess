// Exercises the real WebAssembly build from Node (the same binary the browser uses).
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, it } from 'vitest';
import init, { ChessGame, evaluate, perft, think, validateFen } from '../src/wasm/chess_wasm.js';
import type { GameState, ThinkResult } from '../src/types';

beforeAll(async () => {
  const bytes = readFileSync(fileURLToPath(new URL('../src/wasm/chess_wasm_bg.wasm', import.meta.url)));
  await init({ module_or_path: bytes });
});

describe('wasm rules', () => {
  it('plays moves and reports state', () => {
    const g = new ChessGame();
    expect(g.play('e2e4')).toBe('e4');
    expect(g.playSan('c5')).toBe('c7c5');
    const s = JSON.parse(g.state()) as GameState;
    expect(s.turn).toBe('w');
    expect(s.history.map((h) => h.san)).toEqual(['e4', 'c5']);
    expect(s.opening?.name).toBe('Sicilian Defense');
    g.free();
  });

  it('rejects illegal moves', () => {
    const g = new ChessGame();
    expect(() => g.play('e2e5')).toThrow(/illegal/);
    g.free();
  });

  it('detects checkmate', () => {
    const g = ChessGame.fromUciMoves('', ['f2f3', 'e7e5', 'g2g4', 'd8h4']);
    const s = JSON.parse(g.state()) as GameState;
    expect(s.outcome).toEqual({ code: 'checkmate', winner: 'black', result: '0-1' });
    expect(s.legal).toHaveLength(0);
    g.free();
  });

  it('imports and exports PGN', () => {
    const g = ChessGame.fromPgn('1. d4 Nf6 2. c4 e6 3. Nc3 Bb4 *');
    expect(g.uciMoves()).toEqual(['d2d4', 'g8f6', 'c2c4', 'e7e6', 'b1c3', 'f8b4']);
    const pgn = g.pgn('{"White":"A","Black":"B"}');
    expect(pgn).toContain('[White "A"]');
    expect(pgn).toContain('3. Nc3 Bb4 *');
    g.free();
  });

  it('validates FEN and counts perft', () => {
    expect(validateFen('8/8/8/8/8/8/8/8 w - - 0 1')).not.toBe('');
    expect(validateFen('4k3/8/8/8/8/8/8/4K3 w - - 0 1')).toBe('');
    expect(perft('rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1', 3)).toBe(8902);
    expect(JSON.parse(evaluate('4k3/8/8/8/8/8/8/3QK3 w - - 0 1')).total).toBeGreaterThan(800);
  });
});

describe('wasm search', () => {
  it('finds mate in one at full strength', () => {
    const r = JSON.parse(think('6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1', [], 10, 300, 1, false, undefined)) as ThinkResult;
    expect(r.best).toBe('a1a8');
    expect(r.mate).toBe(1);
    expect(r.san).toBe('Ra8#');
  });

  it('uses the opening book when asked', () => {
    const r = JSON.parse(think('', [], 5, 0, 42, true, undefined)) as ThinkResult;
    expect(r.book).toBe(true);
    expect(['e4', 'd4', 'c4', 'Nf3', 'b3', 'g3', 'f4']).toContain(r.san);
  });

  it('streams progress and returns a legal move at every level', () => {
    for (let level = 1; level <= 10; level += 3) {
      const infos: unknown[] = [];
      const r = JSON.parse(
        think('', ['e2e4', 'e7e5'], level, level >= 7 ? 150 : 0, level, false, (s: string) => infos.push(JSON.parse(s))),
      ) as ThinkResult;
      expect(r.best).toMatch(/^[a-h][1-8][a-h][1-8][qrbn]?$/);
      expect(infos.length).toBeGreaterThan(0);
    }
  });
});
