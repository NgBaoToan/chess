// Practice and challenge: the ladder of levels, the mistakes to practise again
// and the endgames to learn. Pure data and rules; main.ts plays them.

/** A position the user got wrong in a game. */
export interface Drill {
  /** Position before the mistake; also identifies the drill. */
  fen: string;
  /** Game the mistake comes from. */
  game: string;
  /** The mistake, in SAN. */
  played: string;
  best: string;
  bestSan: string;
  solved: boolean;
  /** When it was added, in ms; the newer copy wins when syncing. */
  at: number;
}

export interface Progress {
  /** Best result per challenge level, 0..3 stars. */
  stars: number[];
  /** Newest first. */
  drills: Drill[];
}

export const LEVELS = 10;
export const MAX_DRILLS = 60;
/** A win within this many moves earns a star. */
export const FAST_MOVES = 40;
/** A win with at most this many mistakes and blunders earns a star. */
export const FEW_ERRORS = 1;

export const emptyProgress = (): Progress => ({ stars: Array(LEVELS).fill(0), drills: [] });

/** Endgames White can win, from easy to hard. */
export const ENDGAMES = [
  { id: 'rooks', fen: '8/8/8/4k3/8/8/8/RR2K3 w - - 0 1' },
  { id: 'queen', fen: '8/8/8/4k3/8/8/8/3QK3 w - - 0 1' },
  { id: 'rook', fen: '8/8/8/4k3/8/8/8/R3K3 w - - 0 1' },
  { id: 'pawn', fen: '8/8/4k3/8/4K3/8/4P3/8 w - - 0 1' },
] as const;

const isObj = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null;

function isDrill(v: unknown): v is Drill {
  return (
    isObj(v) &&
    ['fen', 'game', 'played', 'best', 'bestSan'].every((k) => typeof v[k] === 'string' && (v[k] as string).length <= 120) &&
    typeof v.solved === 'boolean' &&
    typeof v.at === 'number'
  );
}

/** Keeps the newest drills, dropping solved ones first. */
function trim(drills: Drill[]): Drill[] {
  const byAge = [...drills].sort((a, b) => b.at - a.at);
  const kept = new Set([...byAge.filter((d) => !d.solved), ...byAge.filter((d) => d.solved)].slice(0, MAX_DRILLS));
  return byAge.filter((d) => kept.has(d));
}

export function sanitizeProgress(raw: unknown): Progress {
  const r = isObj(raw) ? raw : {};
  const stars = Array.isArray(r.stars) ? r.stars : [];
  return {
    stars: emptyProgress().stars.map((_, i) => (Number.isInteger(stars[i]) ? Math.min(3, Math.max(0, stars[i] as number)) : 0)),
    drills: trim(Array.isArray(r.drills) ? r.drills.filter(isDrill) : []),
  };
}

/** Combines the progress of two devices: nothing earned on either is lost. */
export function mergeProgress(a: Progress, b: Progress): Progress {
  const drills = new Map(a.drills.map((d) => [d.fen, d]));
  for (const d of b.drills) {
    const other = drills.get(d.fen);
    if (!other || d.at > other.at) drills.set(d.fen, d);
    else if (d.at === other.at && d.solved) drills.set(d.fen, { ...other, solved: true });
  }
  return { stars: a.stars.map((s, i) => Math.max(s, b.stars[i])), drills: trim([...drills.values()]) };
}

/** Adds mistakes. One from a game already seen stays as it is; repeated in another game, it must be solved again. */
export function addDrills(p: Progress, found: Drill[]): Progress {
  const fresh = found.filter((d) => p.drills.find((o) => o.fen === d.fen)?.game !== d.game);
  const fens = new Set(fresh.map((d) => d.fen));
  return { ...p, drills: trim([...fresh, ...p.drills.filter((d) => !fens.has(d.fen))]) };
}

export function solveDrill(p: Progress, fen: string): Progress {
  return { ...p, drills: p.drills.map((d) => (d.fen === fen ? { ...d, solved: true } : d)) };
}

/** The unsolved drill after `current`, going round; `current` itself only if it is the last one left. */
export function nextDrill(p: Progress, current = ''): Drill | null {
  const at = p.drills.findIndex((d) => d.fen === current);
  const round = [...p.drills.slice(at + 1), ...p.drills.slice(0, at + 1)];
  return round.find((d) => !d.solved) ?? null;
}

/** Level 1 is open; each win opens the next level. */
export function isUnlocked(p: Progress, level: number): boolean {
  return level === 1 || p.stars[level - 2] > 0;
}

/** White on odd levels, Black on even ones. */
export const challengeColor = (level: number): 'w' | 'b' => (level % 2 === 1 ? 'w' : 'b');

/** Stars for a challenge game. `errors` is null until the game has been analysed. */
export function challengeStars(won: boolean, moves: number, errors: number | null): number {
  if (!won) return 0;
  return 1 + Number(moves <= FAST_MOVES) + Number(errors !== null && errors <= FEW_ERRORS);
}

export function withStars(p: Progress, level: number, stars: number): Progress {
  return { ...p, stars: p.stars.map((s, i) => (i === level - 1 ? Math.max(s, stars) : s)) };
}

export const starText = (n: number): string => '★'.repeat(n) + '☆'.repeat(3 - n);
