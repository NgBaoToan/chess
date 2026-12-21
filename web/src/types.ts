// Shapes of the JSON documents produced by the Rust/WASM engine.

export type Color = 'w' | 'b';
export type PieceKind = 'p' | 'n' | 'b' | 'r' | 'q' | 'k';

export interface LegalMove {
  uci: string;
  san: string;
  from: string;
  to: string;
  promotion: PieceKind | null;
  capture: boolean;
  castle: boolean;
  enPassant: boolean;
}

export interface HistoryEntry {
  uci: string;
  san: string;
  from: string;
  to: string;
  color: 'white' | 'black';
  captured: PieceKind | null;
  /** FEN after the move. */
  fen: string;
}

export type OutcomeCode =
  | 'ongoing'
  | 'checkmate'
  | 'stalemate'
  | 'fifty-move'
  | 'threefold'
  | 'insufficient-material'
  // Front-end only outcomes:
  | 'timeout'
  | 'resign'
  | 'agreement';

export interface Outcome {
  code: OutcomeCode;
  winner: 'white' | 'black' | null;
  result: '1-0' | '0-1' | '1/2-1/2' | '*';
}

export interface GameState {
  fen: string;
  startFen: string;
  turn: Color;
  inCheck: boolean;
  checkSquare: string | null;
  outcome: Outcome;
  legal: LegalMove[];
  history: HistoryEntry[];
  opening: { eco: string; name: string } | null;
  halfmoveClock: number;
  fullmoveNumber: number;
  repetitions: number;
}

export interface SearchInfo {
  depth: number;
  seldepth: number;
  /** Centipawns, White's point of view. */
  score: number;
  /** Moves to mate, White's point of view (negative = Black mates). */
  mate: number | null;
  nodes: number;
  nps: number;
  timeMs: number;
  pv: string[];
  pvSan: string[];
}

export interface ThinkResult {
  best: string | null;
  san: string | null;
  ponder: string | null;
  score: number;
  mate: number | null;
  depth: number;
  nodes: number;
  timeMs: number;
  pv: string[];
  pvSan: string[];
  book: boolean;
}

export interface ThinkRequest {
  startFen: string;
  moves: string[];
  level: number;
  movetimeMs: number;
  seed: number;
  useBook: boolean;
}

export type GameMode = 'ai' | 'pvp' | 'watch';
