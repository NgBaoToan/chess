import { beforeEach, describe, expect, it } from 'vitest';
import {
  DEFAULT_SETTINGS,
  clearGame,
  clearUserData,
  loadGame,
  loadLastSetup,
  loadProgress,
  loadSettings,
  mergeState,
  newId,
  sanitizeSavedGame,
  sanitizeSettings,
  sanitizeSetup,
  saveGame,
  saveProgress,
  saveSettings,
  type SavedGame,
} from '../src/storage';

class MemoryStorage {
  data = new Map<string, string>();
  getItem(k: string) {
    return this.data.get(k) ?? null;
  }
  setItem(k: string, v: string) {
    this.data.set(k, v);
  }
  removeItem(k: string) {
    this.data.delete(k);
  }
}

beforeEach(() => {
  (globalThis as unknown as { localStorage: MemoryStorage }).localStorage = new MemoryStorage();
});

const game: SavedGame = {
  version: 1,
  id: '0123456789abcdef',
  setup: { mode: 'ai', kind: 'normal', human: 'b', level: 7, time: { base: 180, inc: 2 }, startFen: '', book: true },
  moves: ['e2e4', 'e7e5', 'g1f3'],
  clocks: [170_000, 175_500],
  forcedOutcome: null,
  flipped: true,
  savedAt: 1,
};

describe('settings', () => {
  it('starts in English when nothing is stored', () => {
    expect(loadSettings()).toEqual(DEFAULT_SETTINGS);
    expect(loadSettings().lang).toBe('en');
  });
  it('round-trips', () => {
    const s = { ...DEFAULT_SETTINGS, theme: 'dark' as const, board: 'blue' as const, sound: false };
    saveSettings(s);
    expect(loadSettings('vi')).toEqual(s);
  });
  it('repairs invalid values field by field', () => {
    const s = sanitizeSettings({ lang: 'fr', theme: 'dark', board: 42, sound: 'yes' });
    expect(s.lang).toBe(DEFAULT_SETTINGS.lang);
    expect(s.theme).toBe('dark');
    expect(s.board).toBe(DEFAULT_SETTINGS.board);
    expect(s.sound).toBe(DEFAULT_SETTINGS.sound);
  });
  it('survives corrupted JSON', () => {
    localStorage.setItem('rustchess.settings.v1', '{not json');
    expect(loadSettings('en')).toEqual({ ...DEFAULT_SETTINGS, lang: 'en' });
  });
});

describe('setup', () => {
  it('clamps numbers', () => {
    const s = sanitizeSetup({ level: 99, time: { base: -5, inc: 1e9 } });
    expect(s.level).toBe(10);
    expect(s.time).toEqual({ base: 0, inc: 180 });
  });
});

describe('saved game', () => {
  it('round-trips', () => {
    saveGame(game);
    expect(loadGame()).toEqual(game);
    clearGame();
    expect(loadGame()).toBeNull();
  });
  it('rejects malformed moves and versions', () => {
    expect(sanitizeSavedGame({ ...game, moves: ['e2e4', 'hello'] })).toBeNull();
    expect(sanitizeSavedGame({ ...game, version: 2 })).toBeNull();
    expect(sanitizeSavedGame('nope')).toBeNull();
  });
  it('drops invalid clocks and normalises forced outcomes', () => {
    const g = sanitizeSavedGame({ ...game, clocks: [1, -1], forcedOutcome: { code: 'resign', winner: 'white', result: '0-1' } });
    expect(g?.clocks).toBeNull();
    expect(g?.forcedOutcome).toEqual({ code: 'resign', winner: 'white', result: '1-0' });
  });
});

describe('account data', () => {
  it('gives old saves an id', () => {
    const { id: _, ...old } = game;
    expect(sanitizeSavedGame(old)?.id).toMatch(/^[0-9a-f]{32}$/);
    expect(newId()).not.toBe(newId());
  });
  it('keeps whichever game is newer', () => {
    saveGame({ ...game, savedAt: 100 });
    mergeState({ game: { ...game, moves: [], savedAt: 50 } });
    expect(loadGame()?.moves).toHaveLength(3);
    mergeState({ game: { ...game, moves: [], savedAt: 150 } });
    expect(loadGame()?.moves).toHaveLength(0);
  });
  it('combines challenge progress', () => {
    saveProgress({ stars: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0], drills: [] });
    mergeState({ progress: { stars: [0, 2], drills: [] } });
    expect(loadProgress().stars.slice(0, 3)).toEqual([1, 2, 0]);
    clearUserData();
    expect(loadProgress().stars[0]).toBe(0);
  });
  it('ignores malformed state', () => {
    saveGame(game);
    mergeState(null);
    mergeState({ game: { version: 9 }, settings: 'x' });
    expect(loadGame()).toEqual(game);
  });
  it('clears games but not settings', () => {
    saveGame(game);
    saveSettings({ ...DEFAULT_SETTINGS, lang: 'en' });
    clearUserData();
    expect(loadGame()).toBeNull();
    expect(loadLastSetup().level).toBe(4);
    expect(loadSettings('vi').lang).toBe('en');
  });
});
