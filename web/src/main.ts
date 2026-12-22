// Chess web application: wires the WASM rules engine, the search worker,
// the board view and the side panels together.

import './style.css';
import * as account from './account';
import { BoardView, type Arrow } from './board';
import { ChessClock } from './clock';
import { CancelledError, EngineClient, buildGame, checkFen, engineVersion, loadRules, readState, ChessGame } from './engine';
import { formatClock, formatNodes, formatScore, material, moveRows, onlyKing } from './format';
import { s, setLang, t } from './i18n';
import { installIcons } from './icons';
import { installPieceStyles } from './pieces';
import {
  DECIDED,
  GLYPH,
  NOTABLE_LOSS,
  graphPath,
  judge,
  lostChance,
  tally,
  winChance,
  winPercent,
  type Judgement,
  type PlyEval,
} from './review';
import { Sounds } from './sound';
import {
  ENDGAMES,
  FAST_MOVES,
  FEW_ERRORS,
  LEVELS,
  addDrills,
  challengeColor,
  challengeStars,
  isUnlocked,
  mergeProgress,
  nextDrill,
  sanitizeProgress,
  solveDrill,
  starText,
  withStars,
  type Drill,
  type Progress,
} from './training';
import {
  DEFAULT_SETUP,
  TIME_CONTROLS,
  clearGame,
  clearUserData,
  loadGame,
  loadLastSetup,
  loadOutbox,
  loadProgress,
  loadOwner,
  loadSettings,
  mergeState,
  newId,
  sanitizeSavedGame,
  saveGame,
  saveLastSetup,
  saveOutbox,
  saveOwner,
  saveProgress,
  saveSettings,
  type BoardTheme,
  type GameSetup,
  type Settings,
  type SyncedState,
  type TimeControl,
} from './storage';
import type { Color, GameState, Outcome, PieceKind, SearchInfo } from './types';

const START_FEN = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1';

/** Thinking time per position when analysing a finished game. */
const REVIEW_MS = 150;
/** Second look at a position whose evaluation dropped right after it. */
const REVIEW_DEEP_MS = 900;

/** The coach's thinking time per position. */
const COACH_MS = 600;

/** Evaluation of a position where the rules have decided the game. */
function decidedEval(end: Outcome): PlyEval {
  const score = end.winner === 'white' ? DECIDED : end.winner === 'black' ? -DECIDED : 0;
  return { score, mate: null, best: null, bestSan: null };
}

interface Review {
  evals: (PlyEval | null)[];
  marks: (Judgement | null)[];
  done: boolean;
}

function timeKind(tc: TimeControl): string {
  return tc.base === 0 ? 'none' : tc.base < 180 ? 'bullet' : tc.base < 600 ? 'blitz' : 'rapid';
}

const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

class App {
  settings: Settings;
  setup: GameSetup = { ...DEFAULT_SETUP };
  moves: string[] = [];
  /** Ply currently shown on the board (moves.length when live). */
  viewPly = 0;
  game!: ChessGame;
  live!: GameState;
  view!: GameState;
  forced: Outcome | null = null;
  clock: ChessClock | null = null;
  flipped = false;
  hintArrow: Arrow | null = null;
  analysis: SearchInfo | null = null;
  analysisFen = '';
  aiThinking = false;
  aiInfo: SearchInfo | null = null;
  bookMove = false;
  resultShownFor = '';
  quietResult = false;
  generation = 0;
  lastLowTimeBeep = 0;
  /** The player asked to see the engine's line during a game against it. */
  revealLine = false;
  review: Review | null = null;
  private reviewer: EngineClient | null = null;
  private scrolledTo = '';
  /** Signed-in user, or null on hosts without accounts. */
  user: string | null = null;
  private gameId = newId();
  private savedContent = '';
  private savedAt = 0;
  /** Set while leaving the page for good, so that cleared data is not written back. */
  private closing = false;
  private syncTimer = 0;
  /** The account's copy has been read, so writing cannot lose a newer game from another device. */
  private merged = false;
  private sendingGames = false;
  /** Practice: judges the user's moves while the computer waits. */
  private coach = new EngineClient();
  private before: { fen: string; eval: Promise<PlyEval> } | null = null;
  private judging = false;
  private verdict: { move: string; mark: Judgement | null; best: string | null } | null = null;
  /** The answer to this drill was shown, so finding it does not count. */
  private helped = false;

  board: BoardView;
  sounds = new Sounds();
  player = new EngineClient();
  analyst = new EngineClient();

  constructor() {
    this.settings = loadSettings();
    this.board = new BoardView($('board'), {
      onMove: (from, to) => void this.onUserMove(from, to),
      onIllegal: () => this.sounds.play('illegal'),
      describe: (sq, piece, target) => {
        const what = piece ? this.pieceName(piece) : s().emptySquare;
        return `${sq}, ${what}${target ? `, ${s().canMoveHere}` : ''}`;
      },
    });
  }

  // ---------------------------------------------------------------- set-up

  async init(): Promise<void> {
    installPieceStyles();
    installIcons();
    this.applySettings();
    const [host] = await Promise.all([account.probe(), loadRules()]);
    this.bindUi();
    await this.enter(host);
    $('about').textContent = t('about', { v: engineVersion() });
    $('app').hidden = false;

    const saved = loadGame();
    let started = false;
    if (saved) {
      try {
        this.savedAt = saved.savedAt;
        this.startGame(saved.setup, saved.moves, saved.clocks, saved.forcedOutcome, saved.flipped, saved.id);
        started = true;
        if (saved.moves.length > 0 && !this.over) this.toast(t('restored'));
      } catch {
        clearGame();
      }
    }
    if (!started) this.startGame({ ...loadLastSetup(), startFen: '' }, []);

    setInterval(() => this.tick(), 100);
    window.addEventListener('pagehide', () => {
      this.save();
      if (this.syncTimer) void this.pushState(true);
    });
    window.addEventListener('online', () => {
      this.sync();
      void this.sendGames();
    });
    if (this.user) {
      this.sync();
      void this.sendGames();
    }
    document.addEventListener('visibilitychange', () => document.visibilityState === 'hidden' && this.save());
    this.registerServiceWorker();
  }

  // ------------------------------------------------------------- accounts

  /** Hosts with accounts let nobody play before signing in. Without a network, the last user may go on. */
  private async enter(host: account.Host): Promise<void> {
    const owner = loadOwner();
    let user: string;
    if (host.kind === 'none' || (host.kind === 'offline' && owner === null)) return;
    if (host.kind === 'signed-in') user = host.username;
    else if (host.kind === 'offline' && owner) {
      this.setUser(owner);
      return;
    } else user = await this.askSignIn(host.kind === 'offline' ? 'network' : '');

    // Another person's games must not end up in this account.
    if (owner && owner !== user) clearUserData();
    saveOwner(user);
    try {
      mergeState(await account.fetchState());
      this.merged = true;
    } catch {
      /* Play on with the local copy; it syncs later. */
    }
    this.settings = loadSettings(this.settings.lang);
    this.applySettings();
    this.setUser(user);
  }

  private setUser(user: string): void {
    this.user = user;
    $('account-name').textContent = user;
    $('btn-account').hidden = false;
    document.documentElement.classList.add('signed-in');
  }

  private askSignIn(error: string): Promise<string> {
    let action: 'login' | 'register' | 'recover' = 'login';
    const name = $<HTMLInputElement>('auth-user');
    const code = $<HTMLInputElement>('auth-code');
    const pass = $<HTMLInputElement>('auth-pass');
    const show = () => {
      const title = { login: t('signIn'), register: t('signUp'), recover: t('resetPassword') }[action];
      $('auth-title').textContent = $('auth-submit').textContent = title;
      $('auth-note').textContent = action === 'recover' ? t('resetNote') : t('authNote');
      $('auth-pass-label').textContent = action === 'recover' ? t('newPassword') : t('password');
      $('auth-switch').textContent = action === 'login' ? t('toSignUp') : t('toSignIn');
      $('auth-lang').textContent = this.settings.lang === 'vi' ? 'English' : 'Tiếng Việt';
      $('auth-forgot').hidden = action !== 'login';
      $('auth-code-field').hidden = action !== 'recover';
      $('auth-user-hint').hidden = action !== 'register';
      $('auth-pass-hint').hidden = action === 'login';
      $('auth-error').textContent = this.authError(error);
      pass.autocomplete = action === 'login' ? 'current-password' : 'new-password';
    };
    const go = (to: typeof action) => {
      action = to;
      error = pass.value = code.value = '';
      show();
      (name.value && to === 'recover' ? code : name).focus();
    };
    show();
    $('auth').hidden = false;
    name.focus();
    $('auth-switch').onclick = () => go(action === 'login' ? 'register' : 'login');
    $('auth-forgot').onclick = () => go('recover');
    $('auth-lang').onclick = () => {
      this.updateSettings({ lang: this.settings.lang === 'vi' ? 'en' : 'vi' });
      show();
    };
    $('auth-show').onchange = (e) => (pass.type = (e.target as HTMLInputElement).checked ? 'text' : 'password');
    return new Promise((resolve) => {
      $('form-auth').onsubmit = async (e) => {
        e.preventDefault();
        const button = $<HTMLButtonElement>('auth-submit');
        if (button.disabled) return;
        button.disabled = true;
        try {
          const user = name.value.trim();
          const done =
            action === 'recover'
              ? await account.recover(user, code.value, pass.value)
              : await account.signIn(action, user, pass.value);
          pass.value = code.value = '';
          if (done.recovery_code) await this.showRecoveryCode(done.recovery_code);
          $('auth').hidden = true;
          resolve(done.username);
        } catch (err) {
          error = err instanceof account.ApiError ? err.code : 'internal';
          show();
          const wrong = error === 'wrong-recovery' ? code : error === 'bad-username' || error === 'username-taken' ? name : pass;
          wrong.focus();
        } finally {
          button.disabled = false;
        }
      };
    });
  }

  private authError(code: string): string {
    return code && (s().authErrors[code] ?? s().authErrors.internal);
  }

  /** Shows a new recovery code until the user confirms having saved it. */
  private showRecoveryCode(code: string): Promise<void> {
    $('code-text').textContent = code;
    const dlg = this.openDialog('dlg-code');
    return new Promise((resolve) => {
      const closed = () => {
        // Esc must not lose the only copy.
        if (dlg.returnValue !== 'ok') return void dlg.showModal();
        dlg.removeEventListener('close', closed);
        $('code-text').textContent = '';
        resolve();
      };
      dlg.addEventListener('close', closed);
    });
  }

  /** Changes to the account that ask for the password again. */
  private manage(action: 'password' | 'recovery' | 'delete'): void {
    const pass = $<HTMLInputElement>('manage-pass');
    const fresh = $<HTMLInputElement>('manage-new');
    const button = $<HTMLButtonElement>('manage-ok');
    const [title, note, ok] = {
      password: [t('changePassword'), t('changePasswordNote'), t('changePassword')],
      recovery: [t('newCode'), t('newCodeNote'), t('createCode')],
      delete: [t('deleteAccount'), t('deleteNote'), t('deleteAccount')],
    }[action];
    $('manage-title').textContent = title;
    $('manage-note').textContent = note;
    button.textContent = ok;
    $('manage-error').textContent = pass.value = fresh.value = '';
    $<HTMLInputElement>('manage-user').value = this.user ?? '';
    $('manage-new-field').hidden = action !== 'password';
    $<HTMLDialogElement>('dlg-account').close();
    const dlg = this.openDialog('dlg-manage');
    pass.focus();
    $('form-manage').onsubmit = async (e) => {
      e.preventDefault();
      if (button.disabled) return;
      button.disabled = true;
      try {
        if (action === 'password') {
          await account.changePassword(pass.value, fresh.value);
          this.toast(t('passwordChanged'));
        } else if (action === 'recovery') {
          const { recovery_code } = await account.newRecoveryCode(pass.value);
          if (recovery_code) void this.showRecoveryCode(recovery_code);
        } else {
          await account.deleteAccount(pass.value);
          this.forget();
        }
        pass.value = fresh.value = '';
        dlg.close();
      } catch (err) {
        this.checkSession(err);
        const code = err instanceof account.ApiError ? err.code : 'internal';
        $('manage-error').textContent = this.authError(code);
        (code === 'short-password' || code === 'long-password' ? fresh : pass).focus();
      } finally {
        button.disabled = false;
      }
    };
  }

  /** Clears this browser after the account is gone or signed out, and starts over. */
  private forget(): void {
    this.closing = true;
    clearUserData();
    saveOwner('');
    location.reload();
  }

  /** Saves settings and the current game to the account shortly after they change. */
  private sync(): void {
    if (!this.user) return;
    clearTimeout(this.syncTimer);
    this.syncTimer = window.setTimeout(() => void this.pushState(), 800);
  }

  private async pushState(leaving = false): Promise<void> {
    clearTimeout(this.syncTimer);
    this.syncTimer = 0;
    const state: SyncedState = { settings: this.settings, setup: loadLastSetup(), game: loadGame(), progress: loadProgress() };
    try {
      if (!this.merged && leaving) return;
      if (!leaving) {
        const remote = (await account.fetchState()) as Partial<SyncedState> | null;
        if (!this.merged) {
          const game = sanitizeSavedGame(remote?.game);
          if (game && game.savedAt > (state.game?.savedAt ?? 0)) state.game = game;
          this.merged = true;
        }
        // Another device may have earned stars since the last look.
        state.progress = mergeProgress(loadProgress(), sanitizeProgress(remote?.progress));
        if (this.closing) return;
        saveProgress(state.progress);
      }
      await account.putState(state, leaving);
    } catch (e) {
      this.checkSession(e); // otherwise offline: the next change, or coming online, retries
    }
  }

  /** The session ended elsewhere or expired: start over at the sign-in screen. */
  private checkSession(e: unknown): void {
    if (!(e instanceof account.ApiError) || e.status !== 401 || this.closing) return;
    this.save();
    this.closing = true;
    location.reload();
  }

  private recordGame(): void {
    const { mode, human, level, startFen } = this.setup;
    if (!this.user || mode === 'watch' || this.moves.length === 0) return;
    const { code, result } = this.outcome;
    saveOutbox([...loadOutbox(), { id: this.gameId, mode, human, level, start_fen: startFen, moves: [...this.moves], code, result }]);
    void this.sendGames();
  }

  private async sendGames(): Promise<void> {
    if (!this.user || this.sendingGames) return;
    this.sendingGames = true;
    try {
      for (let g = loadOutbox()[0]; g; g = loadOutbox()[0]) {
        try {
          await account.putGame(g);
        } catch (e) {
          // Keep it for later, unless the server will never accept it.
          if (!(e instanceof account.ApiError) || ![400, 413, 422].includes(e.status)) {
            this.checkSession(e);
            return;
          }
        }
        const sent = g.id;
        saveOutbox(loadOutbox().filter((x) => x.id !== sent));
      }
    } finally {
      this.sendingGames = false;
    }
  }

  private async openAccount(): Promise<void> {
    $('account-title').textContent = this.user;
    const list = $('game-list');
    const say = (text: string) => {
      const p = document.createElement('p');
      p.textContent = text;
      list.replaceChildren(p);
    };
    say(t('loading'));
    this.openDialog('dlg-account');
    try {
      await this.sendGames();
      const games = await account.fetchGames();
      if (games.length === 0) return say(t('noGames'));
      list.replaceChildren(...games.map((g) => this.gameRow(g)));
    } catch (e) {
      this.checkSession(e);
      say(s().authErrors.network);
    }
  }

  private gameRow(g: account.SavedRecord): HTMLElement {
    const row = document.createElement('button');
    row.type = 'button';
    row.className = 'game-row';
    const won = (g.result === '1-0') === (g.human === 'w');
    const result = g.result === '1/2-1/2' ? t('drawn') : g.mode === 'pvp' ? g.result : won ? t('won') : t('lost');
    const cell = (tag: string, text: string) => {
      const el = document.createElement(tag);
      el.textContent = text;
      return el;
    };
    row.append(
      cell('strong', result),
      cell('span', g.mode === 'pvp' ? t('modePvp') : `${t('computer')} · ${t('level')} ${g.level}`),
      cell('span', new Date(g.finished_at * 1000).toLocaleDateString(this.settings.lang)),
      cell('small', `${s().outcome[g.code] ?? ''} · ${t('moveCount', { n: Math.ceil(g.moves.length / 2) })}`),
    );
    row.addEventListener('click', () => void this.openSaved(g));
    return row;
  }

  private async openSaved(g: account.SavedRecord): Promise<void> {
    $<HTMLDialogElement>('dlg-account').close();
    const playing = !this.over && this.moves.length > 0;
    if (playing && !(await this.confirm(t('openGame'), t('replaceNote'), t('load')))) return;
    const forced: Outcome | null = ['resign', 'timeout', 'agreement'].includes(g.code)
      ? {
          code: g.code as Outcome['code'],
          winner: g.result === '1-0' ? 'white' : g.result === '0-1' ? 'black' : null,
          result: g.result as Outcome['result'],
        }
      : null;
    const setup: GameSetup = { ...this.setup, mode: g.mode, kind: 'normal', human: g.human, level: g.level, time: { base: 0, inc: 0 }, startFen: g.start_fen };
    this.startGame(setup, g.moves, null, forced, undefined, g.id);
    void this.analyse();
  }

  private async leave(): Promise<void> {
    $<HTMLDialogElement>('dlg-account').close();
    try {
      await this.sendGames();
      await this.pushState();
      await account.signOut();
    } catch {
      this.toast(s().authErrors.network);
      return;
    }
    this.forget();
  }

  private registerServiceWorker(): void {
    if (!('serviceWorker' in navigator) || !import.meta.env.PROD) return;
    navigator.serviceWorker
      .register(`${import.meta.env.BASE_URL}sw.js`)
      .then(() => navigator.serviceWorker.ready)
      .then((reg) => {
        // Wait for the engine worker to load too, then hand every asset to the service worker.
        setTimeout(() => {
          const urls = performance.getEntriesByType('resource').map((e) => e.name.split('#')[0]);
          reg.active?.postMessage({ type: 'cache', urls: urls.filter((u) => u.includes('/assets/')) });
        }, 1500);
      })
      .catch(() => {
        /* offline support is optional */
      });
  }

  startGame(
    setup: GameSetup,
    moves: string[],
    clocks: [number, number] | null = null,
    forced: Outcome | null = null,
    flipped?: boolean,
    id = newId(),
  ): void {
    if (setup.kind === 'drill') moves = []; // a drill always starts at its position
    const startFen = setup.startFen.trim() || START_FEN;
    const game = buildGame(startFen, moves); // throws on illegal input
    this.player.cancel();
    this.analyst.cancel();
    this.player.reset();
    this.gameId = id;
    this.clearReview();
    this.clearVerdict();
    this.helped = false;
    this.revealLine = false;
    this.game?.free();
    this.game = game;
    this.setup = { ...setup, startFen: setup.startFen.trim() };
    this.moves = [...moves];
    this.viewPly = moves.length;
    this.forced = forced;
    this.hintArrow = null;
    this.analysis = null;
    this.aiInfo = null;
    this.aiThinking = false;
    this.bookMove = false;
    this.analysisFen = '';
    // A game restored or imported in a finished state should not pop up the result again.
    this.quietResult = forced !== null || moves.length > 0;
    this.resultShownFor = '';
    this.flipped = flipped ?? (setup.mode === 'ai' && setup.human === 'b');
    this.clock = null;
    if (setup.time.base > 0) {
      this.clock = new ChessClock(setup.time.base * 1000, setup.time.inc * 1000);
      if (clocks) this.clock.set(clocks);
    }
    this.generation++;
    this.board.clearAnnotations();
    this.refresh(false);
  }

  // ------------------------------------------------------------- game flow

  get outcome(): Outcome {
    return this.forced ?? this.live.outcome;
  }

  get over(): boolean {
    return this.outcome.code !== 'ongoing';
  }

  get isLive(): boolean {
    return this.viewPly === this.moves.length;
  }

  humanToMove(turn: Color = this.live.turn): boolean {
    if (this.setup.mode === 'pvp') return true;
    if (this.setup.mode === 'watch') return false;
    return turn === this.setup.human;
  }

  private resultKey(): string {
    return `${this.moves.length}:${this.outcome?.code ?? ''}`;
  }

  /** Recomputes state from the move list and re-renders everything. */
  refresh(animate: boolean): void {
    this.live = readState(this.game);
    if (this.isLive) {
      this.view = this.live;
    } else {
      const g = buildGame(this.live.startFen, this.moves.slice(0, this.viewPly));
      this.view = readState(g);
      g.free();
    }
    this.syncClock();
    this.render(animate);
    this.save();
    this.scheduleEngine();
    if (this.over && this.isLive && this.resultShownFor !== this.resultKey()) {
      this.resultShownFor = this.resultKey();
      this.clock?.pause();
      $<HTMLDialogElement>('dlg-confirm').close();
      if (!this.quietResult && this.setup.kind !== 'drill') {
        this.sounds.play('end');
        this.recordGame();
        void this.analyse(); // the review is ready, or on its way, when the result closes
        setTimeout(() => this.showResult(), 450);
      }
      this.settleChallenge();
    }
    this.quietResult = false;
  }

  private syncClock(): void {
    const c = this.clock;
    if (!c) return;
    if (this.over) {
      c.pause();
      return;
    }
    // Clocks start after the first move of each side, like online play.
    const side = this.live.turn === 'w' ? 0 : 1;
    if (this.moves.length >= 2 && c.active !== side) c.start(side);
  }

  private async onUserMove(from: string, to: string): Promise<void> {
    if (!this.isLive || this.over || !this.humanToMove() || this.aiThinking) return;
    const candidates = this.live.legal.filter((m) => m.from === from && m.to === to);
    if (candidates.length === 0) return;
    let uci = candidates[0].uci;
    if (candidates.length > 1) {
      let piece: PieceKind | null = 'q';
      if (!this.settings.autoQueen) piece = await this.board.choosePromotion(to, this.live.turn, s().promotion);
      if (!piece) {
        this.render(false);
        return;
      }
      uci = candidates.find((m) => m.promotion === piece)?.uci ?? candidates[0].uci;
    }
    this.applyMove(uci);
  }

  applyMove(uci: string): void {
    const move = this.live.legal.find((m) => m.uci === uci);
    if (!move) return;
    const mover = this.live.turn === 'w' ? 0 : 1;
    const judged = this.coaching && this.humanToMove();
    this.clearReview();
    this.game.play(uci);
    this.moves.push(uci);
    this.viewPly = this.moves.length;
    this.hintArrow = null;
    this.board.clearAnnotations();
    if (this.clock && this.moves.length > 2) this.clock.press(mover);
    this.generation++;
    // A move that ends a coached game needs no comment; a drill always gets one.
    this.judging = judged && (this.setup.kind === 'drill' || readState(this.game).outcome.code === 'ongoing');
    this.refresh(this.settings.animation);
    if (this.judging) void this.judgeMove(uci);
    $('announce').textContent = t('played', { color: mover === 0 ? t('white') : t('black'), move: move.san });
    this.playMoveSound(move.san, move.capture, move.castle, move.promotion !== null);
  }

  private playMoveSound(san: string, capture: boolean, castle: boolean, promo: boolean): void {
    if (this.over) return; // the end sound plays instead
    if (san.includes('+')) this.sounds.play('check');
    else if (promo) this.sounds.play('promote');
    else if (castle) this.sounds.play('castle');
    else if (capture) this.sounds.play('capture');
    else this.sounds.play('move');
  }

  private scheduleEngine(): void {
    const gen = this.generation;
    // Live analysis of the position on the board.
    const fen = this.view.fen;
    if (this.settings.evalBar && !this.noHelp && this.view.outcome.code === 'ongoing' && !(this.forced && this.isLive)) {
      if (this.analysisFen !== fen) {
        this.analysisFen = fen;
        this.analysis = null;
        const moves = this.moves.slice(0, this.viewPly);
        this.analyst
          .think({ startFen: this.live.startFen, moves, level: 10, movetimeMs: 2500, seed: 1, useBook: false }, (info) => {
            if (this.analysisFen === fen) {
              this.analysis = info;
              this.renderEngine();
            }
          })
          .catch(() => {});
      }
    } else {
      this.analyst.cancel();
      this.analysisFen = '';
      this.analysis = null;
    }

    // The coach looks at the position while the user is still thinking.
    if (this.coaching && this.isLive && !this.over && this.humanToMove() && this.before?.fen !== this.live.fen) {
      const look = this.evaluate(this.moves, COACH_MS);
      look.catch(() => {});
      this.before = { fen: this.live.fen, eval: look };
    }

    // Engine move.
    if (this.judging || this.verdict || this.setup.kind === 'drill') return;
    if (!this.isLive || this.over || this.humanToMove() || this.aiThinking) return;
    this.aiThinking = true;
    this.aiInfo = null;
    this.bookMove = false;
    this.renderStatus();
    const started = performance.now();
    const level = this.setup.level;
    let movetime = 0;
    if (this.clock) {
      const left = this.clock.timeLeft(this.live.turn === 'w' ? 0 : 1);
      const budget = Math.max(50, Math.min(left / 30 + this.clock.incMs * 0.7, left / 4));
      // Weak levels are fast anyway; only cap strong levels by the clock.
      if (level >= 7) movetime = Math.round(Math.min(budget, [250, 700, 1500, 3000][level - 7]));
    }
    this.player
      .think(
        {
          startFen: this.live.startFen,
          moves: [...this.moves],
          level,
          movetimeMs: movetime,
          seed: Math.floor(Math.random() * 2 ** 31),
          useBook: this.setup.book,
        },
        (info) => {
          this.aiInfo = info;
          this.renderEngine();
        },
      )
      .then((r) => {
        const minDelay = this.setup.mode === 'watch' ? 500 : 280;
        const wait = Math.max(0, minDelay - (performance.now() - started));
        setTimeout(() => {
          if (gen !== this.generation) return;
          this.aiThinking = false;
          this.bookMove = r.book;
          if (r.best) this.applyMove(r.best);
          else this.renderStatus();
        }, wait);
      })
      .catch((e) => {
        if (gen === this.generation) this.aiThinking = false;
        if (!(e instanceof CancelledError)) {
          this.toast(t('engineError', { e: String(e?.message ?? e) }));
          this.renderStatus();
        }
      });
  }

  takeBack(): void {
    if (this.moves.length === 0 || this.setup.kind === 'challenge') return;
    this.clearVerdict();
    this.player.cancel();
    this.aiThinking = false;
    let n = 1;
    if (this.setup.mode === 'ai') {
      // Undo back to the human's previous turn.
      const humanIsWhite = this.setup.human === 'w';
      const startBlack = this.live.startFen.split(' ')[1] === 'b';
      const turnAfter = (k: number): Color => ((k % 2 === 0) !== startBlack ? 'w' : 'b');
      n = 0;
      do n++;
      while (n < this.moves.length && turnAfter(this.moves.length - n) !== (humanIsWhite ? 'w' : 'b'));
      if (turnAfter(this.moves.length - n) !== (humanIsWhite ? 'w' : 'b')) return;
    }
    this.clearReview();
    if (this.over) this.gameId = newId(); // playing on from a finished game makes a new one
    for (let i = 0; i < n; i++) {
      this.game.undo();
      this.moves.pop();
    }
    this.viewPly = this.moves.length;
    this.forced = null;
    this.hintArrow = null;
    this.resultShownFor = '';
    this.generation++;
    this.refresh(false);
  }

  async hint(): Promise<void> {
    if (!this.isLive || this.over || !this.humanToMove() || this.noHelp) return;
    const gen = this.generation;
    $('btn-hint').classList.add('busy');
    const helper = new EngineClient();
    try {
      const r = await helper.think({
        startFen: this.live.startFen,
        moves: [...this.moves],
        level: 10,
        movetimeMs: 1200,
        seed: 7,
        useBook: false,
      });
      if (gen !== this.generation || !r.best) return;
      this.hintArrow = { from: r.best.slice(0, 2), to: r.best.slice(2, 4), kind: 'hint' };
      this.render(false);
    } catch {
      /* cancelled */
    } finally {
      helper.dispose();
      $('btn-hint').classList.remove('busy');
    }
  }

  async resign(): Promise<void> {
    if (this.over || this.moves.length === 0 || this.setup.kind === 'drill') return;
    if (!(await this.confirm(t('resignConfirm'), t('resignNote'), t('resign'))) || this.over) return;
    const loser: Color = this.setup.mode === 'ai' ? this.setup.human : this.live.turn;
    const winner = loser === 'w' ? 'black' : 'white';
    this.forced = { code: 'resign', winner, result: winner === 'white' ? '1-0' : '0-1' };
    this.player.cancel();
    this.aiThinking = false;
    this.generation++;
    this.refresh(false);
  }

  async offerDraw(): Promise<void> {
    if (this.over || this.moves.length === 0) return;
    if (this.setup.mode === 'ai') {
      // The computer accepts when its own evaluation is clearly worse.
      const a = this.analysis ?? this.aiInfo;
      const engineSign = this.setup.human === 'w' ? -1 : 1; // engine plays the other colour
      const engineScore = a ? (a.mate !== null ? Math.sign(a.mate) * 10000 : a.score) * engineSign : 0;
      if (engineScore > -150 || this.moves.length < 20) {
        this.toast(t('drawDeclined'));
        return;
      }
      this.toast(t('drawAccepted'));
    } else if (this.setup.mode === 'watch') {
      return;
    } else if (!(await this.confirm(t('drawConfirm'), t('drawNote'), t('drawYes'))) || this.over) {
      return;
    }
    this.forced = { code: 'agreement', winner: null, result: '1/2-1/2' };
    this.player.cancel();
    this.aiThinking = false;
    this.generation++;
    this.refresh(false);
  }

  rematch(): void {
    this.startGame(this.setup, [], null, null, this.flipped);
  }

  // ------------------------------------------------- practice and challenge

  private get coaching(): boolean {
    return this.setup.kind === 'coach' || this.setup.kind === 'drill';
  }

  /** Drills and running challenges are played without any help from the engine. */
  private get noHelp(): boolean {
    return this.setup.kind === 'drill' || (this.setup.kind === 'challenge' && !this.over);
  }

  private clearVerdict(): void {
    this.judging = false;
    this.verdict = null;
  }

  private updateProgress(p: Progress): void {
    saveProgress(p);
    this.sync();
  }

  private async evaluate(moves: string[], movetimeMs: number): Promise<PlyEval> {
    const { startFen } = this.live;
    const r = await this.coach.think({ startFen, moves: [...moves], level: 10, movetimeMs, seed: 1, useBook: false });
    return { score: r.score, mate: r.mate, best: r.best, bestSan: r.san };
  }

  /** Compares the position before and after the user's move, and speaks up if it was a mistake. */
  private async judgeMove(uci: string): Promise<void> {
    const gen = this.generation;
    const { outcome, history } = this.live;
    const moves = [...this.moves];
    const { color, san } = history[history.length - 1];
    const before = this.before;
    try {
      if (!before) throw new CancelledError();
      let a = await before.eval;
      if (gen !== this.generation) return;
      const b = outcome.code === 'ongoing' ? await this.evaluate(moves, COACH_MS) : decidedEval(outcome);
      if (gen !== this.generation) return;
      if (lostChance(a, b, color === 'white') >= NOTABLE_LOSS) {
        // Look longer before blaming the user, as in the review.
        a = await this.evaluate(moves.slice(0, -1), REVIEW_DEEP_MS);
        if (gen !== this.generation) return;
        before.eval = Promise.resolve(a);
      }
      const mark = judge(a, b, color === 'white', uci);
      const drill = this.setup.kind === 'drill';
      if (drill || mark === 'mistake' || mark === 'blunder') this.verdict = { move: san, mark, best: a.best };
      if (drill && !mark && !this.helped) this.updateProgress(solveDrill(loadProgress(), this.live.startFen));
    } catch (e) {
      if (gen !== this.generation) return;
      this.before = null;
      if (!(e instanceof CancelledError)) this.toast(t('engineError', { e: String((e as Error)?.message ?? e) }));
    }
    this.judging = false;
    this.render(false);
    this.scheduleEngine();
  }

  /** Takes the mistake back and points out the better move. */
  private showBetter(): void {
    const best = this.verdict?.best;
    this.helped = true;
    this.takeBack();
    if (!best) return;
    this.hintArrow = { from: best.slice(0, 2), to: best.slice(2, 4), kind: 'hint' };
    this.render(false);
  }

  private startDrill(drill: Drill | null): void {
    if (!drill) return;
    const human = drill.fen.split(' ')[1] === 'b' ? 'b' : 'w';
    this.startGame({ ...DEFAULT_SETUP, kind: 'drill', human, startFen: drill.fen }, []);
  }

  private startChallenge(level: number): void {
    this.startGame({ ...DEFAULT_SETUP, kind: 'challenge', level, human: challengeColor(level) }, []);
  }

  /** Remembers the user's mistakes from a reviewed game as positions to practise. */
  private collectDrills(rv: Review): void {
    if (this.setup.mode !== 'ai' || this.setup.kind === 'drill' || !this.over) return;
    const { history, startFen } = this.live;
    const mine = this.setup.human === 'w' ? 'white' : 'black';
    const found = rv.marks.flatMap((m, k): Drill[] => {
      const e = rv.evals[k];
      if ((m !== 'mistake' && m !== 'blunder') || history[k].color !== mine || !e?.best || !e.bestSan) return [];
      const fen = k === 0 ? startFen : history[k - 1].fen;
      return [{ fen, game: this.gameId, played: history[k].san, best: e.best, bestSan: e.bestSan, solved: false, at: Date.now() }];
    });
    if (found.length > 0) this.updateProgress(addDrills(loadProgress(), found));
  }

  private challengeResult(): { won: boolean; fast: boolean; errors: number | null; stars: number } {
    const mine = this.setup.human === 'w' ? 'white' : 'black';
    const won = this.outcome.winner === mine;
    const moves = this.live.history.filter((h) => h.color === mine).length;
    const sums = this.review?.done ? tally(this.review.marks, this.live.history.map((h) => h.color))[mine] : null;
    const errors = sums && sums.mistake + sums.blunder;
    return { won, fast: moves <= FAST_MOVES, errors, stars: challengeStars(won, moves, errors) };
  }

  /** Saves the stars of a finished challenge: at once for the win, again when the review has counted the mistakes. */
  private settleChallenge(): void {
    if (this.setup.kind !== 'challenge' || !this.over) return;
    const { stars } = this.challengeResult();
    const old = loadProgress();
    if (stars > old.stars[this.setup.level - 1]) this.updateProgress(withStars(old, this.setup.level, stars));
    this.renderTraining();
  }

  private challengeText(): string {
    const n = this.setup.level;
    const r = this.challengeResult();
    if (!r.won) return t('challengeLost', { n });
    const line = (ok: boolean, what: string) => `${ok ? '★' : '☆'} ${what}`;
    const clean = r.errors !== null ? line(r.errors <= FEW_ERRORS, t('challengeClean')) : this.review ? `☆ ${t('challengeWait')}` : '';
    // Without a review the mistakes are unknown, but an earlier one may have been counted.
    const stars = r.errors === null && !this.review ? Math.max(r.stars, loadProgress().stars[n - 1]) : r.stars;
    return [t('challengeWon', { n, stars: starText(stars) }), line(r.fast, t('challengeFast')), clean].filter(Boolean).join('\n');
  }

  /** The panel in which the coach speaks, drills are set and challenges are scored. */
  private renderTraining(): void {
    const { kind, level } = this.setup;
    const v = this.verdict;
    const label = v ? `${v.move}${v.mark ? GLYPH[v.mark] : ''}` : '';
    let text = '';
    let actions: [string, () => void][] = [];
    if (this.judging) text = t('coachChecking');
    else if (kind === 'coach' && v?.mark && !this.over) {
      text = t('coachMistake', { move: label, mark: `(${s().judgement[v.mark].toLowerCase()})` });
      actions = [
        [t('takeBack'), () => this.takeBack()],
        [t('showBetter'), () => this.showBetter()],
        [
          t('playOn'),
          () => {
            this.clearVerdict();
            this.setView(this.moves.length);
            this.render(false);
            this.scheduleEngine();
          },
        ],
      ];
    } else if (kind === 'drill') {
      const progress = loadProgress();
      const drill = progress.drills.find((d) => d.fen === this.live.startFen);
      const next = nextDrill(progress, this.live.startFen);
      if (!v) text = drill ? t('drillTask', { move: drill.played }) : t('drillTaskPlain');
      else if (v.mark) {
        text = t('drillWrong', { move: label });
        actions = [
          [t('tryAgain'), () => this.takeBack()],
          [t('showAnswer'), () => this.showBetter()],
        ];
      } else {
        text = this.helped ? t('drillShown') : t('drillRight', { move: label });
        actions = [next ? [t('nextPosition'), () => this.startDrill(next)] : [t('finish'), () => this.openNewGame('practice')]];
      }
    } else if (kind === 'challenge') {
      text = this.over ? this.challengeText() : t('challengeStatus', { n: level });
      if (this.canAdvance) actions = [[t('nextLevel'), () => this.startChallenge(level + 1)]];
    }
    $('coach').hidden = !text;
    if ($('coach-text').textContent !== text) $('coach-text').textContent = text;
    $('coach-actions').replaceChildren(
      ...actions.map(([name, run], i) => {
        const b = document.createElement('button');
        b.type = 'button';
        b.className = i === 0 ? 'btn primary' : 'btn';
        b.textContent = name;
        b.addEventListener('click', run);
        return b;
      }),
    );

    const scored = kind === 'challenge' && this.over;
    $('result-extra').hidden = !scored;
    $('result-extra').textContent = scored ? text : '';
    $('result-next').hidden = !this.canAdvance;
    $('result-rematch').classList.toggle('primary', !this.canAdvance);
  }

  /** The level on the board was just won and another one follows. */
  private get canAdvance(): boolean {
    return this.setup.kind === 'challenge' && this.over && this.challengeResult().won && this.setup.level < LEVELS;
  }

  // --------------------------------------------------------------- review

  private clearReview(): void {
    this.reviewer?.dispose();
    this.reviewer = null;
    this.review = null;
  }

  /** Evaluates every position of the game, then marks the moves that lost ground. */
  async analyse(): Promise<void> {
    this.clearReview();
    const moves = [...this.moves];
    const n = moves.length;
    if (n === 0) return;
    const rv: Review = { evals: Array(n + 1).fill(null), marks: Array(n).fill(null), done: false };
    const engine = new EngineClient();
    this.review = rv;
    this.reviewer = engine;
    this.renderMoves();
    this.renderReview();
    const history = this.live.history;
    const isWhite = (k: number) => history[k].color === 'white';
    const search = async (ply: number, movetimeMs: number): Promise<PlyEval> => {
      const r = await engine.think({
        startFen: this.live.startFen,
        moves: moves.slice(0, ply),
        level: 10,
        movetimeMs,
        seed: 1,
        useBook: false,
      });
      return { score: r.score, mate: r.mate, best: r.best, bestSan: r.san };
    };
    /** (Re)judges move k from the evaluations around it. */
    const mark = (k: number) => {
      const a = rv.evals[k];
      const b = rv.evals[k + 1];
      if (a && b) rv.marks[k] = judge(a, b, isWhite(k), moves[k]);
    };
    try {
      for (let i = 0; i <= n; i++) {
        const end = this.live.outcome;
        if (i === n && end.code !== 'ongoing') {
          // The rules decided the game: no search needed.
          rv.evals[i] = decidedEval(end);
        } else rv.evals[i] = await search(i, REVIEW_MS);
        if (this.review !== rv) return;
        const before = i > 0 ? rv.evals[i - 1] : null;
        const after = rv.evals[i];
        if (before && after) {
          // A quick search can miss a refutation and even recommend the losing move
          // itself, so look longer before blaming (or excusing) the player.
          if (lostChance(before, after, isWhite(i - 1)) >= NOTABLE_LOSS) {
            rv.evals[i - 1] = await search(i - 1, REVIEW_DEEP_MS);
            if (this.review !== rv) return;
            mark(i - 2);
            mark(i - 1);
            this.renderMoves(); // only when marks may have changed: rebuilding the list interrupts clicks
          }
        }
        this.renderReview();
      }
      rv.done = true;
      this.collectDrills(rv);
      this.renderReview();
      this.settleChallenge();
    } catch (e) {
      if (this.review !== rv) return;
      this.review = null;
      this.renderMoves();
      this.renderReview();
      if (!(e instanceof CancelledError)) this.toast(t('engineError', { e: String((e as Error)?.message ?? e) }));
    } finally {
      engine.dispose();
      if (this.reviewer === engine) this.reviewer = null;
    }
  }

  /** "12. Nf3" or "12… Nf6" for the move that led to `ply`. */
  private moveLabel(ply: number): string {
    if (ply === 0) return t('startPosition');
    const row = moveRows(this.live.history, this.live.startFen).find((r) => r.white === ply - 1 || r.black === ply - 1);
    const mark = this.review?.marks[ply - 1];
    return `${row?.num}${row?.white === ply - 1 ? '.' : '…'} ${this.live.history[ply - 1].san}${mark ? GLYPH[mark] : ''}`;
  }

  private renderReview(): void {
    const rv = this.review;
    const n = this.moves.length;
    const canAnalyse = n > 0 && this.setup.kind !== 'drill' && (this.over || (this.setup.mode === 'pvp' && !this.clock && n >= 10));
    $('post-game').hidden = !canAnalyse && (!this.over || this.setup.kind === 'drill');
    $('btn-rematch').hidden = !this.over;
    $('btn-analyse').hidden = !canAnalyse || !!rv?.done;
    if (rv && !rv.done) {
      const pct = Math.round((rv.evals.filter(Boolean).length / (n + 1)) * 100);
      $('analyse-label').textContent = `${t('analysing', { n: pct })} · ${t('stop')}`;
    } else $('analyse-label').textContent = t('review');
    $('review').hidden = !rv;
    if (!rv) return;

    const now = rv.evals[this.viewPly];
    const white = now ? winPercent(now) : null;
    $('win-white').textContent = `${t('white')} ${white === null ? '–' : `${white}%`}`;
    $('win-black').textContent = `${t('black')} ${white === null ? '–' : `${100 - white}%`}`;
    $('win-fill').style.width = `${white ?? 50}%`;

    const svg = $('graph').querySelector('svg') as SVGSVGElement;
    svg.setAttribute('viewBox', `0 0 ${n} 100`);
    svg.setAttribute('aria-label', t('graphLabel'));
    svg.querySelector('path')?.setAttribute('d', graphPath(rv.evals));
    $('graph-cursor').style.left = `${(this.viewPly / n) * 100}%`;
    $('graph-dots').innerHTML = rv.marks
      .map((m, i) => {
        const e = rv.evals[i + 1];
        if (!m || m === 'inaccuracy' || !e) return '';
        return `<i class="${m}" style="left:${((i + 1) / n) * 100}%;top:${100 - winChance(e) * 100}%"></i>`;
      })
      .join('');

    const mark = rv.marks[this.viewPly - 1];
    const note = $('review-note');
    if (mark) {
      const best = rv.evals[this.viewPly - 1]?.bestSan;
      note.textContent = `${this.moveLabel(this.viewPly)} ${s().judgement[mark]}.${best ? ` ${t('better', { move: best })}.` : ''}`;
    } else if (rv.done) {
      const sums = tally(rv.marks, this.live.history.map((h) => h.color));
      const line = (c: 'white' | 'black') => {
        const parts = (['blunder', 'mistake', 'inaccuracy'] as Judgement[])
          .filter((k) => sums[c][k] > 0)
          .map((k) => `${sums[c][k]} ${s().judgement[k].toLowerCase()}`);
        return `<span><b>${t(c)}</b> ${parts.join(', ') || t('noErrors')}</span>`;
      };
      note.innerHTML = line('white') + line('black');
    } else note.textContent = '';
  }

  private showGraphTip(ply: number | null): void {
    const tip = $('graph-tip');
    const e = ply === null ? null : this.review?.evals[ply];
    tip.hidden = !e;
    if (!e || ply === null) return;
    const final = ply === this.moves.length && this.live.outcome.code !== 'ongoing';
    tip.textContent = `${this.moveLabel(ply)}  ${final ? this.live.outcome.result : `${t('white')} ${winPercent(e)}%`}`;
    const frac = ply / this.moves.length;
    tip.style.left = `${frac * 100}%`;
    tip.style.translate = `${-frac * 100}% 0`;
  }

  setView(ply: number): void {
    const p = Math.max(0, Math.min(this.moves.length, ply));
    if (p === this.viewPly) return;
    const forward = p === this.viewPly + 1;
    this.viewPly = p;
    this.hintArrow = null;
    this.refresh(forward && this.settings.animation);
  }

  private tick(): void {
    const c = this.clock;
    if (!c || this.over) {
      if (c) this.renderClocks();
      return;
    }
    const flag = c.flagged();
    if (flag !== null) {
      const loser: Color = flag === 0 ? 'w' : 'b';
      const winnerColor: Color = loser === 'w' ? 'b' : 'w';
      // A side that only has its king left cannot win on time.
      const draw = onlyKing(this.live.fen, winnerColor);
      this.forced = draw
        ? { code: 'timeout', winner: null, result: '1/2-1/2' }
        : { code: 'timeout', winner: winnerColor === 'w' ? 'white' : 'black', result: winnerColor === 'w' ? '1-0' : '0-1' };
      this.player.cancel();
      this.aiThinking = false;
      this.generation++;
      this.refresh(false);
      return;
    }
    const active = c.active;
    if (active !== null && this.humanToMove(active === 0 ? 'w' : 'b')) {
      const left = c.timeLeft(active);
      if (left < 10_000 && performance.now() - this.lastLowTimeBeep > 1000) {
        this.lastLowTimeBeep = performance.now();
        this.sounds.play('lowtime');
      }
    }
    this.renderClocks();
  }

  save(): void {
    if (!this.live || this.closing) return;
    const c = this.clock;
    const content = JSON.stringify([this.gameId, this.moves, this.forced]);
    if (content !== this.savedContent) {
      // The first save after loading keeps the stored game's time, or 0 for the empty
      // board of a new browser, which must not win over a game kept in the account.
      if (this.savedContent) this.savedAt = Date.now();
      this.savedContent = content;
      this.sync();
    }
    saveGame({
      version: 1,
      id: this.gameId,
      setup: this.setup,
      moves: this.moves,
      clocks: c ? [c.timeLeft(0), c.timeLeft(1)] : null,
      forcedOutcome: this.forced,
      flipped: this.flipped,
      savedAt: this.savedAt,
    });
  }

  // ------------------------------------------------------------- rendering

  get orientation(): Color {
    return this.flipped ? 'b' : 'w';
  }

  render(animate: boolean): void {
    const v = this.view;
    const last = v.history.at(-1);
    const interactive = this.isLive && !this.over && this.humanToMove() && !this.aiThinking;
    const arrows: Arrow[] = [];
    if (this.hintArrow && this.isLive) arrows.push(this.hintArrow);
    this.board.render({
      fen: v.fen,
      orientation: this.orientation,
      lastMove: last ? { from: last.from, to: last.to } : null,
      check: v.checkSquare,
      legal: interactive ? v.legal : [],
      showLegal: this.settings.legalHints,
      coords: this.settings.coords,
      animate,
      arrows,
    });
    this.renderStatus();
    this.renderMoves();
    this.renderPlayers();
    this.renderEngine();
    this.renderButtons();
    this.renderReview();
    this.renderTraining();
  }

  private renderStatus(): void {
    const el = $('status');
    const st = this.view;
    let text: string;
    let cls = '';
    if (!this.isLive) {
      text = t('reviewing', { move: this.moveLabel(this.viewPly) });
      cls = 'review';
    } else if (this.over) {
      const o = this.outcome;
      const reason = s().outcome[o.code] ?? '';
      text = `${this.resultHeadline(o)} · ${reason}`;
      cls = 'over';
    } else if (this.aiThinking) {
      text = t('thinking');
      cls = 'thinking';
    } else if (this.setup.mode === 'ai' && this.humanToMove()) {
      text = st.inCheck ? `${t('yourTurn')} — ${t('check')}` : t('yourTurn');
      cls = 'your-turn';
    } else {
      text = st.turn === 'w' ? t('whiteToMove') : t('blackToMove');
      if (st.inCheck) text += ` — ${t('check')}`;
    }
    // Only touch the live region when it changes, so screen readers do not repeat it.
    if ($('status-text').textContent !== text) $('status-text').textContent = text;
    $('btn-live').hidden = this.isLive;
    el.className = `status ${cls}`;
    const op = st.opening ?? this.live.opening;
    $('opening').textContent = op ? `${op.eco} · ${op.name}` : '';
  }

  private resultHeadline(o: Outcome): string {
    if (!o.winner) return t('drawResult');
    if (this.setup.mode === 'ai') {
      return (o.winner === 'white') === (this.setup.human === 'w') ? t('youWin') : t('youLose');
    }
    return o.winner === 'white' ? t('whiteWins') : t('blackWins');
  }

  private renderMoves(): void {
    const ol = $('moves');
    const h = this.live.history;
    if (h.length === 0) {
      this.scrolledTo = '';
      ol.innerHTML = `<li class="empty">${t('noMoves')}</li>`;
      return;
    }
    const rows = moveRows(h, this.live.startFen);
    const mark = (i: number) => {
      const m = this.review?.marks[i];
      return m ? `<span class="glyph ${m}" title="${s().judgement[m]}">${GLYPH[m]}</span>` : '';
    };
    const focused = ol.contains(document.activeElement) ? (document.activeElement as HTMLElement).dataset.ply : undefined;
    const cell = (i: number | undefined) =>
      i === undefined
        ? '<span class="mv empty"></span>'
        : `<button type="button" class="mv${i + 1 === this.viewPly ? ' current" aria-current="true' : ''}" data-ply="${i + 1}">${h[i].san}${mark(i)}</button>`;
    ol.innerHTML = rows
      .map((r) => `<li><span class="num">${r.num}.</span>${r.white === undefined ? '<span class="mv">…</span>' : cell(r.white)}${cell(r.black)}</li>`)
      .join('');
    if (this.over && this.isLive) ol.insertAdjacentHTML('beforeend', `<li class="result">${this.outcome.result}</li>`);
    if (focused) ol.querySelector<HTMLElement>(`[data-ply="${focused}"]`)?.focus({ preventScroll: true });
    // Follow the current move, but leave the list alone when only its marks changed.
    const at = `${this.viewPly}/${h.length}/${this.over}`;
    if (at === this.scrolledTo) return;
    this.scrolledTo = at;
    // Scroll only the list (scrollIntoView would also scroll the page on phones).
    const cur = ol.querySelector<HTMLElement>('.current');
    ol.scrollTop = cur ? cur.offsetTop - (ol.clientHeight - cur.offsetHeight) / 2 : 0;
    ol.scrollLeft = cur ? cur.offsetLeft - (ol.clientWidth - cur.offsetWidth) / 2 : 0;
  }

  /** "wK" → "white king" in the current language. */
  private pieceName(piece: string): string {
    const color = (piece[0] === 'w' ? t('white') : t('black')).toLowerCase();
    return t('pieceName', { color, piece: s().pieces[piece[1].toLowerCase()] });
  }

  private playerName(color: Color): string {
    const lvl = `${t('computer')} · ${t('level')} ${this.setup.level} (${s().levelNames[this.setup.level - 1]})`;
    if (this.setup.mode === 'watch') return `${t('computer')} · ${t('level')} ${this.setup.level}`;
    if (this.setup.mode === 'pvp') return `${color === 'w' ? t('white') : t('black')}`;
    return color === this.setup.human ? t('you') : lvl;
  }

  private renderPlayers(): void {
    const mat = material(this.view.history, this.view.fen);
    const card = (color: Color) => {
      const caps = color === 'w' ? mat.byWhite : mat.byBlack;
      const capColor = color === 'w' ? 'b' : 'w';
      const adv = color === 'w' ? mat.balance : -mat.balance;
      const capturedHtml = caps.map((k) => `<span class="piece mini cap-${capColor} ${capColor}${k.toUpperCase()}"></span>`).join('');
      const thinking = this.aiThinking && this.live.turn === color && this.isLive;
      return `<div class="player ${this.live.turn === color && !this.over ? 'to-move' : ''}">
        <span class="piece avatar ${color}K"></span>
        <div class="player-info">
          <div class="player-name">${this.playerName(color)}${thinking ? '<span class="dots"><i></i><i></i><i></i></span>' : ''}</div>
          <div class="captured">${capturedHtml}${adv > 0 ? `<span class="adv">+${adv}</span>` : ''}</div>
        </div>
        ${this.clock ? `<div class="clock" data-color="${color}"></div>` : ''}
      </div>`;
    };
    const top: Color = this.orientation === 'w' ? 'b' : 'w';
    $('card-top').innerHTML = card(top);
    $('card-bottom').innerHTML = card(top === 'w' ? 'b' : 'w');
    this.renderClocks();
  }

  private renderClocks(): void {
    const c = this.clock;
    if (!c) return;
    document.querySelectorAll<HTMLElement>('.clock').forEach((el) => {
      const side = el.dataset.color === 'w' ? 0 : 1;
      const left = c.timeLeft(side);
      el.textContent = formatClock(left);
      el.classList.toggle('running', c.active === side);
      el.classList.toggle('low', left < 20_000);
    });
  }

  private renderEngine(): void {
    const info = this.analysis ?? (this.setup.level >= 7 ? this.aiInfo : null);
    const ended = this.over && this.isLive;
    const visible = !!info && this.settings.evalBar && !ended && !this.noHelp;
    const book = this.bookMove && !visible && !ended && !this.noHelp;
    $('engine').hidden = !visible && !book;
    $('engine-score').textContent = visible ? formatScore(info.score, info.mate) : '';
    $('engine-meta').textContent = visible
      ? `${t('depth')} ${info.depth} · ${formatNodes(info.nodes)} ${t('nodes')}`
      : book
        ? `${t('engine')}: ${t('book')}`
        : '';
    // Naming the best move would play the game for the user, so it takes a click.
    const secret = visible && this.setup.mode === 'ai' && !this.over && !this.revealLine;
    $('engine-pv').textContent = !visible ? '' : secret ? t('lineHidden') : info.pvSan.slice(0, 10).join(' ');
    $('btn-line').hidden = !secret;
  }

  private renderButtons(): void {
    const n = this.moves.length;
    ($('nav-first') as HTMLButtonElement).disabled = this.viewPly === 0;
    ($('nav-prev') as HTMLButtonElement).disabled = this.viewPly === 0;
    ($('nav-next') as HTMLButtonElement).disabled = this.viewPly === n;
    ($('nav-last') as HTMLButtonElement).disabled = this.viewPly === n;
    ($('btn-undo') as HTMLButtonElement).disabled = n === 0 || this.setup.mode === 'watch' || this.setup.kind === 'challenge';
    ($('btn-hint') as HTMLButtonElement).disabled = this.noHelp || !this.isLive || this.over || !this.humanToMove() || this.aiThinking;
    ($('btn-resign') as HTMLButtonElement).disabled = this.setup.kind === 'drill' || this.over || n === 0 || this.setup.mode === 'watch';
    ($('btn-draw') as HTMLButtonElement).disabled = this.setup.kind === 'drill' || this.over || n === 0 || this.setup.mode === 'watch';
  }

  private showResult(): void {
    const o = this.outcome;
    if (o.code === 'ongoing') return;
    $('result-title').textContent = this.resultHeadline(o);
    $('result-reason').textContent = `${s().outcome[o.code]} · ${o.result}`;
    const icon = $('result-icon');
    icon.className = `result-trophy ${o.winner ? `piece ${o.winner === 'white' ? 'wK' : 'bK'}` : 'draw'}`;
    this.openDialog('dlg-result');
  }

  // ------------------------------------------------------------- settings

  applySettings(): void {
    const st = this.settings;
    setLang(st.lang);
    document.documentElement.lang = st.lang;
    const dark = st.theme === 'dark' || (st.theme === 'system' && matchMedia('(prefers-color-scheme: dark)').matches);
    document.documentElement.dataset.theme = dark ? 'dark' : 'light';
    document.querySelector('meta[name="theme-color"]')?.setAttribute('content', dark ? '#15171a' : '#f3f1ec');
    document.documentElement.dataset.board = st.board;
    this.sounds.enabled = st.sound;
    document.title = t('appName');
    document.querySelectorAll<HTMLElement>('[data-i18n]').forEach((el) => {
      el.textContent = (s() as unknown as Record<string, string>)[el.dataset.i18n ?? ''] ?? '';
    });
    document.querySelectorAll<HTMLElement>('[data-i18n-title]').forEach((el) => {
      const v = (s() as unknown as Record<string, string>)[el.dataset.i18nTitle ?? ''] ?? '';
      el.title = el.dataset.key ? `${v} (${el.dataset.key})` : v;
      el.setAttribute('aria-label', v);
    });
    document.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>('[data-i18n-placeholder]').forEach((el) => {
      el.placeholder = (s() as unknown as Record<string, string>)[el.dataset.i18nPlaceholder ?? ''] ?? '';
    });
    $('moves').setAttribute('aria-label', t('moves'));
    $('board').setAttribute('aria-label', t('board'));
    const keys: [string, string][] = [
      ['← →', t('scBrowse')],
      ['Home End', t('scEnds')],
      ['H', t('hint')],
      ['F', t('flip')],
      ['N', t('newGame')],
      ['Ctrl+Z', t('undo')],
      ['← ↑ ↓ → Enter', t('scBoard')],
    ];
    $('keys').innerHTML = keys
      .map(([k, v]) => `<div><dt>${k.split(' ').map((x) => `<kbd>${x}</kbd>`).join(' ')}</dt><dd>${v}</dd></div>`)
      .join('');
    if (this.live) {
      $('about').textContent = t('about', { v: engineVersion() });
      this.render(false);
    }
  }

  private updateSettings(patch: Partial<Settings>): void {
    const evalWasOn = this.settings.evalBar;
    this.settings = { ...this.settings, ...patch };
    saveSettings(this.settings);
    this.sync();
    this.applySettings();
    if (evalWasOn !== this.settings.evalBar) {
      this.analysisFen = '';
      this.scheduleEngine();
    }
  }

  // ------------------------------------------------------------- dialogs

  /** Opens a dialog with a clean return value, so that Esc never repeats an earlier choice. */
  private openDialog(id: string): HTMLDialogElement {
    const dlg = $<HTMLDialogElement>(id);
    dlg.returnValue = '';
    if (!dlg.open) dlg.showModal();
    return dlg;
  }

  private confirm(title: string, note: string, ok: string): Promise<boolean> {
    $('confirm-title').textContent = title;
    $('confirm-note').textContent = note;
    $('confirm-ok').textContent = ok;
    const dlg = this.openDialog('dlg-confirm');
    return new Promise((resolve) => dlg.addEventListener('close', () => resolve(dlg.returnValue === 'ok'), { once: true }));
  }

  private bindUi(): void {
    document.querySelectorAll<HTMLDialogElement>('dialog').forEach((dlg) => {
      dlg.querySelector('[data-close]')?.addEventListener('click', () => dlg.close());
      // A press that starts and ends on the backdrop closes the dialog.
      let onBackdrop = false;
      dlg.addEventListener('pointerdown', (e) => (onBackdrop = e.target === dlg));
      dlg.addEventListener('click', (e) => onBackdrop && e.target === dlg && dlg.close());
    });
    $('btn-new').addEventListener('click', () => this.openNewGame());
    $('btn-account').addEventListener('click', () => void this.openAccount());
    $('btn-signout').addEventListener('click', () => void this.leave());
    document.querySelectorAll<HTMLElement>('[data-manage]').forEach((b) => {
      b.addEventListener('click', () => this.manage(b.dataset.manage as 'password' | 'recovery' | 'delete'));
    });
    $('btn-settings').addEventListener('click', () => this.openSettings());
    $('btn-io').addEventListener('click', () => this.openIo());
    $('btn-undo').addEventListener('click', () => this.takeBack());
    $('btn-hint').addEventListener('click', () => void this.hint());
    $('btn-flip').addEventListener('click', () => {
      this.flipped = !this.flipped;
      this.render(false);
      this.save();
    });
    $('btn-resign').addEventListener('click', () => void this.resign());
    $('btn-draw').addEventListener('click', () => void this.offerDraw());
    $('btn-live').addEventListener('click', () => this.setView(this.moves.length));
    $('btn-rematch').addEventListener('click', () => this.rematch());
    $('btn-analyse').addEventListener('click', () => {
      if (!this.review) return void this.analyse();
      this.clearReview();
      this.renderMoves();
      this.renderReview();
    });
    $('btn-line').addEventListener('click', () => {
      this.revealLine = true;
      this.renderEngine();
    });
    const graph = $('graph');
    const plyAt = (e: MouseEvent) => {
      const r = graph.getBoundingClientRect();
      return Math.max(0, Math.min(this.moves.length, Math.round(((e.clientX - r.left) / r.width) * this.moves.length)));
    };
    graph.addEventListener('pointermove', (e) => this.showGraphTip(plyAt(e)));
    graph.addEventListener('pointerleave', () => this.showGraphTip(null));
    graph.addEventListener('click', (e) => this.setView(plyAt(e)));
    $('nav-first').addEventListener('click', () => this.setView(0));
    $('nav-prev').addEventListener('click', () => this.setView(this.viewPly - 1));
    $('nav-next').addEventListener('click', () => this.setView(this.viewPly + 1));
    $('nav-last').addEventListener('click', () => this.setView(this.moves.length));
    $('moves').addEventListener('click', (e) => {
      const b = (e.target as HTMLElement).closest<HTMLElement>('[data-ply]');
      if (b) this.setView(Number(b.dataset.ply));
    });
    $('dlg-result').addEventListener('close', () => {
      const v = ($('dlg-result') as HTMLDialogElement).returnValue;
      if (v === 'new') this.openNewGame();
      else if (v === 'rematch') this.rematch();
      else if (v === 'next') this.startChallenge(this.setup.level + 1);
      else if (v === 'review') {
        if (!this.review) void this.analyse();
        $('review').scrollIntoView({ block: 'nearest' }); // below the board on phones
      }
    });
    matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => this.applySettings());

    document.addEventListener('keydown', (e) => {
      if ($('app').hidden || document.querySelector('dialog[open]') || this.board.picking) return;
      const tag = (e.target as HTMLElement).tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
      if (e.key === 'ArrowLeft') this.setView(this.viewPly - 1);
      else if (e.key === 'ArrowRight') this.setView(this.viewPly + 1);
      else if (e.key === 'Home') this.setView(0);
      else if (e.key === 'End') this.setView(this.moves.length);
      else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') this.takeBack();
      else if (e.ctrlKey || e.metaKey || e.altKey) return;
      else if (e.key.toLowerCase() === 'f') $('btn-flip').click();
      else if (e.key.toLowerCase() === 'h') void this.hint();
      else if (e.key.toLowerCase() === 'n') this.openNewGame();
      else return;
      e.preventDefault();
    });

    this.bindNewGameDialog();
    this.bindSettingsDialog();
    this.bindIoDialog();
  }

  private bindNewGameDialog(): void {
    const form = $('form-new') as HTMLFormElement;
    const level = $('in-level') as HTMLInputElement;
    const updateLevel = () => {
      const n = Number(level.value);
      $('level-out').textContent = `${n} · ${s().levelNames[n - 1]}`;
    };
    level.addEventListener('input', updateLevel);
    form.addEventListener('change', () => this.updateNewGameForm());
    /** Starts a special game from its own button instead of the form's. */
    const pick = (id: string, start: (value: string) => void) =>
      $(id).addEventListener('click', (e) => {
        const b = (e.target as HTMLElement).closest<HTMLButtonElement>('button');
        if (!b) return;
        $<HTMLDialogElement>('dlg-new').close();
        start(b.value);
      });
    pick('ladder', (level) => this.startChallenge(Number(level)));
    pick('btn-drills', () => this.startDrill(nextDrill(loadProgress())));
    pick('endgames', (fen) => this.startGame({ ...DEFAULT_SETUP, kind: 'coach', level: LEVELS, startFen: fen }, []));
    ($('in-fen') as HTMLInputElement).addEventListener('input', () => {
      const v = ($('in-fen') as HTMLInputElement).value.trim();
      const e = v ? checkFen(v) : '';
      $('fen-error').textContent = e ? t('invalidFen', { e }) : '';
      ($('btn-start') as HTMLButtonElement).disabled = !!e;
    });
    $('dlg-new').addEventListener('close', () => {
      if (($('dlg-new') as HTMLDialogElement).returnValue !== 'start') return;
      const coached = this.newGameTab === 'practice';
      const mode = coached ? 'ai' : ((form.elements.namedItem('mode') as RadioNodeList).value as GameSetup['mode']);
      let color = (form.elements.namedItem('color') as RadioNodeList).value;
      if (color === 'random') color = Math.random() < 0.5 ? 'w' : 'b';
      const tc = TIME_CONTROLS[Number((form.elements.namedItem('time') as RadioNodeList).value)] ?? TIME_CONTROLS[0];
      const setup: GameSetup = {
        mode,
        kind: coached ? 'coach' : 'normal',
        human: color as Color,
        level: Number(level.value),
        time: coached ? { base: 0, inc: 0 } : { ...tc },
        startFen: coached ? '' : ($('in-fen') as HTMLInputElement).value.trim(),
        book: ($('in-book') as HTMLInputElement).checked,
      };
      saveLastSetup(coached ? { ...loadLastSetup(), human: setup.human, level: setup.level } : setup);
      try {
        this.startGame(setup, [], null, null, mode === 'ai' ? color === 'b' : false);
      } catch (err) {
        this.toast(t('invalidFen', { e: String((err as Error)?.message ?? err) }));
      }
    });
  }

  private get newGameTab(): string {
    return (($('form-new') as HTMLFormElement).elements.namedItem('tab') as RadioNodeList).value;
  }

  /** Shows the fields that belong to the chosen tab and mode. */
  private updateNewGameForm(): void {
    const tab = this.newGameTab;
    const play = tab === 'play';
    const practice = tab === 'practice';
    const mode = (($('form-new') as HTMLFormElement).elements.namedItem('mode') as RadioNodeList).value;
    $('seg-mode').hidden = $('field-time').hidden = $('new-more').hidden = !play;
    $('seg-color').hidden = !practice && !(play && mode === 'ai');
    $('field-level').hidden = !practice && !(play && mode !== 'pvp');
    $('coach-note').hidden = $('tab-practice').hidden = !practice;
    $('tab-challenge').hidden = tab !== 'challenge';
    const start = $<HTMLButtonElement>('btn-start');
    start.hidden = tab === 'challenge';
    // Disabled too, or Enter would still start a game.
    start.disabled = tab === 'challenge' || (play && !!$('fen-error').textContent);
  }

  /** Fills in the levels, mistakes and endgames on offer. */
  private renderNewGameExtras(): void {
    const progress = loadProgress();
    $('ladder').innerHTML = progress.stars
      .map((n, i) => {
        const open = isUnlocked(progress, i + 1);
        const label = `${t('level')} ${i + 1}, ${s().levelNames[i]}, ${open ? t('starsOf', { n }) : t('locked')}`;
        return `<button class="btn" type="button" value="${i + 1}" aria-label="${label}" title="${label}"${open ? '' : ' disabled'}>
          <strong>${i + 1}</strong><small>${open ? starText(n) : t('locked')}</small></button>`;
      })
      .join('');
    const left = progress.drills.filter((d) => !d.solved).length;
    const drills = $<HTMLButtonElement>('btn-drills');
    drills.disabled = left === 0;
    drills.textContent = left > 0 ? t('drillsStart', { n: left }) : progress.drills.length > 0 ? t('drillsDone') : t('drillsNone');
    $('endgames').innerHTML = ENDGAMES.map(
      (g) => `<button class="btn" type="button" value="${g.fen}">${s().endgameNames[g.id]}</button>`,
    ).join('');
  }

  openNewGame(tab: 'play' | 'practice' | 'challenge' = 'play'): void {
    const form = $('form-new') as HTMLFormElement;
    (form.elements.namedItem('tab') as RadioNodeList).value = tab;
    this.renderNewGameExtras();
    const last = loadLastSetup();
    (form.elements.namedItem('mode') as RadioNodeList).value = last.mode;
    (form.elements.namedItem('color') as RadioNodeList).value = last.human;
    const level = $('in-level') as HTMLInputElement;
    level.value = String(last.level);
    $('level-out').textContent = `${last.level} · ${s().levelNames[last.level - 1]}`;
    const idx = TIME_CONTROLS.findIndex((tc) => tc.base === last.time.base && tc.inc === last.time.inc);
    $('time-grid').innerHTML = TIME_CONTROLS.map(
      (tc, i) => `<label><input type="radio" name="time" value="${i}"${i === Math.max(0, idx) ? ' checked' : ''} />
        <strong>${tc.base === 0 ? '∞' : `${tc.base / 60}+${tc.inc}`}</strong><small>${s().timeKinds[timeKind(tc)]}</small></label>`,
    ).join('');
    $('replace-note').hidden = this.over || this.moves.length === 0;
    ($('in-fen') as HTMLInputElement).value = '';
    $('fen-error').textContent = '';
    ($('in-book') as HTMLInputElement).checked = last.book;
    this.updateNewGameForm();
    this.openDialog('dlg-new');
  }

  private bindSettingsDialog(): void {
    const boards: BoardTheme[] = ['wood', 'green', 'blue', 'slate'];
    const sw = $('set-board');
    sw.innerHTML = boards
      .map((b) => `<button type="button" class="swatch" data-board-swatch="${b}" title="${b}"><i></i><i></i><i></i><i></i></button>`)
      .join('');
    sw.addEventListener('click', (e) => {
      const b = (e.target as HTMLElement).closest<HTMLElement>('[data-board-swatch]');
      if (!b) return;
      this.updateSettings({ board: b.dataset.boardSwatch as BoardTheme });
      this.syncSettingsForm();
    });
    const bindCheck = (id: string, key: keyof Settings) =>
      $(id).addEventListener('change', (e) => this.updateSettings({ [key]: (e.target as HTMLInputElement).checked } as Partial<Settings>));
    bindCheck('set-sound', 'sound');
    bindCheck('set-coords', 'coords');
    bindCheck('set-legal', 'legalHints');
    bindCheck('set-anim', 'animation');
    bindCheck('set-eval', 'evalBar');
    bindCheck('set-queen', 'autoQueen');
    $('set-lang').addEventListener('change', (e) => {
      this.updateSettings({ lang: (e.target as HTMLSelectElement).value as Settings['lang'] });
      this.syncSettingsForm();
    });
    $('set-theme').addEventListener('change', (e) =>
      this.updateSettings({ theme: (e.target as HTMLSelectElement).value as Settings['theme'] }),
    );
  }

  private syncSettingsForm(): void {
    const st = this.settings;
    ($('set-lang') as HTMLSelectElement).value = st.lang;
    ($('set-theme') as HTMLSelectElement).value = st.theme;
    ($('set-sound') as HTMLInputElement).checked = st.sound;
    ($('set-coords') as HTMLInputElement).checked = st.coords;
    ($('set-legal') as HTMLInputElement).checked = st.legalHints;
    ($('set-anim') as HTMLInputElement).checked = st.animation;
    ($('set-eval') as HTMLInputElement).checked = st.evalBar;
    ($('set-queen') as HTMLInputElement).checked = st.autoQueen;
    document.querySelectorAll<HTMLElement>('[data-board-swatch]').forEach((b) => {
      b.classList.toggle('active', b.dataset.boardSwatch === st.board);
      b.setAttribute('aria-pressed', String(b.dataset.boardSwatch === st.board));
      b.title = s().boards[b.dataset.boardSwatch ?? ''] ?? '';
      b.setAttribute('aria-label', b.title);
    });
  }

  openSettings(): void {
    this.syncSettingsForm();
    this.openDialog('dlg-settings');
  }

  private pgnText(): string {
    const today = new Date();
    const date = `${today.getFullYear()}.${String(today.getMonth() + 1).padStart(2, '0')}.${String(today.getDate()).padStart(2, '0')}`;
    const tags: Record<string, string> = {
      Event: this.setup.mode === 'ai' ? 'Game vs computer' : 'Casual game',
      Site: location.host || 'Chess',
      Date: date,
      White: this.pgnName('w'),
      Black: this.pgnName('b'),
    };
    if (this.forced) {
      tags.Result = this.forced.result;
      tags.Termination = this.forced.code === 'timeout' ? 'time forfeit' : this.forced.code === 'resign' ? 'resignation' : 'agreement';
    }
    if (this.setup.time.base > 0) tags.TimeControl = `${this.setup.time.base}+${this.setup.time.inc}`;
    return this.game.pgn(JSON.stringify(tags));
  }

  private pgnName(c: Color): string {
    if (this.setup.mode === 'pvp') return '?';
    if (this.setup.mode === 'watch' || c !== this.setup.human) return `Computer level ${this.setup.level}`;
    return 'Player';
  }

  private bindIoDialog(): void {
    const copy = async (text: string, btn: HTMLElement) => {
      try {
        await navigator.clipboard.writeText(text);
        const old = btn.textContent;
        btn.textContent = t('copied');
        setTimeout(() => (btn.textContent = old), 1200);
      } catch {
        /* clipboard unavailable */
      }
    };
    $('code-copy').addEventListener('click', (e) => void copy($('code-text').textContent ?? '', e.currentTarget as HTMLElement));
    $('io-copy-fen').addEventListener('click', (e) => void copy(($('io-fen') as HTMLInputElement).value, e.currentTarget as HTMLElement));
    $('io-copy-pgn').addEventListener('click', (e) => void copy(($('io-pgn') as HTMLTextAreaElement).value, e.currentTarget as HTMLElement));
    $('io-download').addEventListener('click', () => {
      const blob = new Blob([this.pgnText()], { type: 'application/x-chess-pgn' });
      const a = document.createElement('a');
      a.href = URL.createObjectURL(blob);
      a.download = `chess-${new Date().toISOString().slice(0, 10)}.pgn`;
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 1000);
    });
    $('io-load').addEventListener('click', () => {
      const text = ($('io-paste') as HTMLTextAreaElement).value.trim();
      if (!text) return;
      try {
        this.importText(text);
        ($('dlg-io') as HTMLDialogElement).close();
      } catch (err) {
        $('io-error').textContent = t('loadError', { e: String((err as Error)?.message ?? err) });
      }
    });
  }

  /** Loads a PGN game or a FEN position. Imported games open in two-player mode for analysis. */
  importText(text: string): void {
    const looksLikeFen = !text.includes('[') && !/\d\.\s*\S/.test(text) && text.split('/').length === 8;
    if (looksLikeFen) {
      const e = checkFen(text);
      if (e) throw new Error(e);
      this.startGame({ ...this.setup, mode: 'pvp', kind: 'normal', startFen: text, time: { base: 0, inc: 0 } }, []);
      return;
    }
    const g = ChessGame.fromPgn(text);
    const st = readState(g);
    const moves = g.uciMoves();
    g.free();
    const startFen = st.startFen === START_FEN ? '' : st.startFen;
    this.startGame({ ...this.setup, mode: 'pvp', kind: 'normal', startFen, time: { base: 0, inc: 0 } }, moves, null, null, false);
  }

  openIo(): void {
    ($('io-fen') as HTMLInputElement).value = this.view.fen;
    ($('io-pgn') as HTMLTextAreaElement).value = this.pgnText();
    ($('io-paste') as HTMLTextAreaElement).value = '';
    $('io-error').textContent = '';
    this.openDialog('dlg-io');
  }

  private toastTimer = 0;
  toast(msg: string): void {
    const el = $('toast');
    el.textContent = msg;
    el.hidden = false;
    el.classList.add('show');
    clearTimeout(this.toastTimer);
    this.toastTimer = window.setTimeout(() => {
      el.classList.remove('show');
      setTimeout(() => (el.hidden = true), 300);
    }, 2600);
  }
}

const app = new App();
// Exposed for debugging and automated browser tests.
(globalThis as unknown as { chess: App }).chess = app;
app.init().catch((e) => {
  document.body.insertAdjacentHTML('afterbegin', `<p class="fatal">Failed to start: ${String(e?.message ?? e)}</p>`);
});
