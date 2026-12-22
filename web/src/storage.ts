// Persistence of settings and the unfinished game (localStorage), with
// validation so a corrupted or outdated entry can never break the app.

import type { FinishedGame } from './account';
import type { GameMode, Outcome } from './types';
import type { Lang } from './i18n';
import { mergeProgress, sanitizeProgress, type Progress } from './training';

export type ThemeSetting = 'light' | 'dark' | 'system';
export type BoardTheme = 'wood' | 'green' | 'blue' | 'slate';

export interface Settings {
  lang: Lang;
  theme: ThemeSetting;
  board: BoardTheme;
  sound: boolean;
  coords: boolean;
  legalHints: boolean;
  animation: boolean;
  /** Live engine analysis. The name dates from the bar that used to go with it. */
  evalBar: boolean;
  autoQueen: boolean;
}

export interface TimeControl {
  /** Base time in seconds (0 = unlimited). */
  base: number;
  /** Increment per move in seconds. */
  inc: number;
}

/** Special games against the computer: with a coach, one position to solve, or a challenge level. */
export type GameKind = 'normal' | 'coach' | 'drill' | 'challenge';

export interface GameSetup {
  mode: GameMode;
  kind: GameKind;
  /** Colour the human plays in 'ai' mode. */
  human: 'w' | 'b';
  level: number;
  time: TimeControl;
  startFen: string;
  book: boolean;
}

export interface SavedGame {
  version: 1;
  /** Identifies the game in the user's history. */
  id: string;
  setup: GameSetup;
  moves: string[];
  /** Remaining clock times in ms [white, black], if timed. */
  clocks: [number, number] | null;
  /** Result decided outside the rules engine (resign, timeout, agreement). */
  forcedOutcome: Outcome | null;
  flipped: boolean;
  /** When the moves or the result last changed; the newer copy wins when syncing. */
  savedAt: number;
}

// The keys keep the project's former name so existing saved games still load.
const SETTINGS_KEY = 'rustchess.settings.v1';
const GAME_KEY = 'rustchess.game.v1';

export const DEFAULT_SETTINGS: Settings = {
  lang: 'en',
  theme: 'system',
  board: 'wood',
  sound: true,
  coords: true,
  legalHints: true,
  animation: true,
  evalBar: true,
  autoQueen: false,
};

export const DEFAULT_SETUP: GameSetup = {
  mode: 'ai',
  kind: 'normal',
  human: 'w',
  level: 4,
  time: { base: 0, inc: 0 },
  startFen: '',
  book: true,
};

export const TIME_CONTROLS: TimeControl[] = [
  { base: 0, inc: 0 },
  { base: 60, inc: 0 },
  { base: 180, inc: 2 },
  { base: 300, inc: 0 },
  { base: 300, inc: 3 },
  { base: 600, inc: 0 },
  { base: 900, inc: 10 },
  { base: 1800, inc: 0 },
];

type KV = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;

function store(): KV | null {
  try {
    return globalThis.localStorage ?? null;
  } catch {
    return null; // e.g. disabled storage / sandboxed iframe
  }
}

const isObj = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v);
const oneOf = <T extends string>(v: unknown, opts: readonly T[], d: T): T => (opts.includes(v as T) ? (v as T) : d);
const bool = (v: unknown, d: boolean): boolean => (typeof v === 'boolean' ? v : d);

export function sanitizeSettings(raw: unknown): Settings {
  const r = isObj(raw) ? raw : {};
  const d = DEFAULT_SETTINGS;
  return {
    lang: oneOf(r.lang, ['vi', 'en'] as const, d.lang),
    theme: oneOf(r.theme, ['light', 'dark', 'system'] as const, d.theme),
    board: oneOf(r.board, ['wood', 'green', 'blue', 'slate'] as const, d.board),
    sound: bool(r.sound, d.sound),
    coords: bool(r.coords, d.coords),
    legalHints: bool(r.legalHints, d.legalHints),
    animation: bool(r.animation, d.animation),
    evalBar: bool(r.evalBar, d.evalBar),
    autoQueen: bool(r.autoQueen, d.autoQueen),
  };
}

export function sanitizeSetup(raw: unknown): GameSetup {
  const r = isObj(raw) ? raw : {};
  const d = DEFAULT_SETUP;
  const time = isObj(r.time) ? r.time : {};
  const num = (v: unknown, lo: number, hi: number, dv: number) =>
    typeof v === 'number' && Number.isFinite(v) ? Math.min(hi, Math.max(lo, Math.round(v))) : dv;
  const mode = oneOf(r.mode, ['ai', 'pvp', 'watch'] as const, d.mode);
  return {
    mode,
    kind: mode === 'ai' ? oneOf(r.kind, ['normal', 'coach', 'drill', 'challenge'] as const, d.kind) : 'normal',
    human: oneOf(r.human, ['w', 'b'] as const, d.human),
    level: num(r.level, 1, 10, d.level),
    time: { base: num(time.base, 0, 7200, 0), inc: num(time.inc, 0, 180, 0) },
    startFen: typeof r.startFen === 'string' ? r.startFen.slice(0, 120) : '',
    book: bool(r.book, d.book),
  };
}

/** Random id; works without crypto.randomUUID, which plain-HTTP pages lack. */
export function newId(): string {
  return [...crypto.getRandomValues(new Uint8Array(16))].map((b) => b.toString(16).padStart(2, '0')).join('');
}

const UCI_RE = /^[a-h][1-8][a-h][1-8][nbrq]?$/;

/** Validates the shape of a saved game. Legality is checked later by replaying it. */
export function sanitizeSavedGame(raw: unknown): SavedGame | null {
  if (!isObj(raw) || raw.version !== 1) return null;
  if (!Array.isArray(raw.moves) || raw.moves.length > 2000 || !raw.moves.every((m) => typeof m === 'string' && UCI_RE.test(m))) {
    return null;
  }
  let clocks: [number, number] | null = null;
  if (Array.isArray(raw.clocks) && raw.clocks.length === 2 && raw.clocks.every((c) => typeof c === 'number' && c >= 0 && Number.isFinite(c))) {
    clocks = [raw.clocks[0] as number, raw.clocks[1] as number];
  }
  let forced: Outcome | null = null;
  if (isObj(raw.forcedOutcome)) {
    const o = raw.forcedOutcome;
    const code = oneOf(o.code, ['timeout', 'resign', 'agreement'] as const, 'resign');
    const winner = o.winner === 'white' || o.winner === 'black' ? o.winner : null;
    const result = winner === 'white' ? '1-0' : winner === 'black' ? '0-1' : '1/2-1/2';
    forced = { code, winner, result };
  }
  return {
    version: 1,
    id: typeof raw.id === 'string' && /^[a-zA-Z0-9-]{8,64}$/.test(raw.id) ? raw.id : newId(),
    setup: sanitizeSetup(raw.setup),
    moves: raw.moves as string[],
    clocks,
    forcedOutcome: forced,
    flipped: bool(raw.flipped, false),
    savedAt: typeof raw.savedAt === 'number' ? raw.savedAt : 0,
  };
}

function readJson(key: string): unknown {
  const s = store();
  if (!s) return null;
  try {
    const text = s.getItem(key);
    return text ? JSON.parse(text) : null;
  } catch {
    return null;
  }
}

function writeJson(key: string, value: unknown): void {
  try {
    store()?.setItem(key, JSON.stringify(value));
  } catch {
    // Quota exceeded or storage disabled: persistence is best-effort.
  }
}

export function loadSettings(defaultLang: Lang = DEFAULT_SETTINGS.lang): Settings {
  const raw = readJson(SETTINGS_KEY);
  if (raw === null) return { ...DEFAULT_SETTINGS, lang: defaultLang };
  return sanitizeSettings(raw);
}

export function saveSettings(s: Settings): void {
  writeJson(SETTINGS_KEY, s);
}

export function loadGame(): SavedGame | null {
  return sanitizeSavedGame(readJson(GAME_KEY));
}

export function saveGame(g: SavedGame): void {
  writeJson(GAME_KEY, g);
}

export function clearGame(): void {
  try {
    store()?.removeItem(GAME_KEY);
  } catch {
    /* ignore */
  }
}

export const LAST_SETUP_KEY = 'rustchess.setup.v1';

export function loadLastSetup(): GameSetup {
  return sanitizeSetup(readJson(LAST_SETUP_KEY));
}

export function saveLastSetup(setup: GameSetup): void {
  writeJson(LAST_SETUP_KEY, setup);
}

// ---------------------------------------------------------------- accounts

const OWNER_KEY = 'rustchess.owner.v1';
const OUTBOX_KEY = 'rustchess.outbox.v1';
const PROGRESS_KEY = 'rustchess.progress.v1';

/** Whose data this browser holds: a user name, "" after signing out, null if accounts were never used here. */
export function loadOwner(): string | null {
  const v = readJson(OWNER_KEY);
  return typeof v === 'string' ? v : null;
}

export function saveOwner(name: string): void {
  writeJson(OWNER_KEY, name);
}

/** Finished games the server has not confirmed yet. */
export function loadOutbox(): FinishedGame[] {
  const v = readJson(OUTBOX_KEY);
  return Array.isArray(v) ? v.filter((g): g is FinishedGame => isObj(g) && typeof g.id === 'string') : [];
}

export function saveOutbox(games: FinishedGame[]): void {
  writeJson(OUTBOX_KEY, games.slice(-50));
}

/** Challenge stars and mistakes to practise. */
export function loadProgress(): Progress {
  return sanitizeProgress(readJson(PROGRESS_KEY));
}

export function saveProgress(p: Progress): void {
  writeJson(PROGRESS_KEY, p);
}

/** Removes one user's games from a shared browser. Settings such as the language stay. */
export function clearUserData(): void {
  for (const key of [GAME_KEY, LAST_SETUP_KEY, OUTBOX_KEY, PROGRESS_KEY]) {
    try {
      store()?.removeItem(key);
    } catch {
      /* ignore */
    }
  }
}

/** What an account keeps on the server besides finished games. */
export interface SyncedState {
  settings: Settings;
  setup: GameSetup;
  game: SavedGame | null;
  progress: Progress;
}

/** Brings this browser up to date with the account. A game that is newer here is kept. */
export function mergeState(raw: unknown): void {
  if (!isObj(raw)) return;
  if (isObj(raw.settings)) saveSettings(sanitizeSettings(raw.settings));
  if (isObj(raw.setup)) saveLastSetup(sanitizeSetup(raw.setup));
  saveProgress(mergeProgress(loadProgress(), sanitizeProgress(raw.progress)));
  const remote = sanitizeSavedGame(raw.game);
  const local = loadGame();
  if (remote && (!local || remote.savedAt > local.savedAt)) saveGame(remote);
}
