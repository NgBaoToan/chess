// Client for the account API of chess-server. Static hosts such as GitHub Pages
// have no API: there the app runs without accounts and keeps data on the device.

export interface FinishedGame {
  id: string;
  mode: 'ai' | 'pvp';
  human: 'w' | 'b';
  level: number;
  start_fen: string;
  moves: string[];
  code: string;
  result: string;
}

export type SavedRecord = FinishedGame & { finished_at: number };

export type Host =
  /** No accounts on this host. */
  | { kind: 'none' }
  /** Accounts exist, or may exist, but the server cannot be reached. */
  | { kind: 'offline' }
  | { kind: 'signed-out' }
  | { kind: 'signed-in'; username: string };

/** `code` is the server's error code, or "network" when there was no usable answer. */
export class ApiError extends Error {
  constructor(
    readonly code: string,
    readonly status = 0,
  ) {
    super(code);
    this.name = 'ApiError';
  }
}

const TIMEOUT_MS = 6000;

async function request(method: string, path: string, body?: unknown, keepalive = false): Promise<Response> {
  try {
    return await fetch(new URL(`api/${path}`, document.baseURI), {
      method,
      keepalive,
      signal: AbortSignal.timeout(TIMEOUT_MS),
      headers: body === undefined ? undefined : { 'content-type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
  } catch {
    throw new ApiError('network');
  }
}

const isJson = (r: Response) => (r.headers.get('content-type') ?? '').includes('json');

async function call<T>(method: string, path: string, body?: unknown, keepalive = false): Promise<T> {
  const res = await request(method, path, body, keepalive);
  const data: unknown = isJson(res) ? await res.json().catch(() => null) : null;
  if (!res.ok) throw new ApiError((data as { error?: string } | null)?.error ?? 'network', res.status);
  return data as T;
}

/** Finds out whether this host has accounts and who is signed in. */
export async function probe(): Promise<Host> {
  let res: Response;
  try {
    res = await request('GET', 'auth/me');
  } catch {
    return { kind: 'offline' };
  }
  if (res.status >= 500) return { kind: 'offline' };
  // Static hosts answer with a 404 or with the app's own page.
  if (!res.ok || !isJson(res)) return { kind: 'none' };
  const data = (await res.json().catch(() => null)) as { user?: { username: string } | null } | null;
  if (!data || !('user' in data)) return { kind: 'none' };
  return data.user ? { kind: 'signed-in', username: data.user.username } : { kind: 'signed-out' };
}

/** `recovery_code` comes with every new code and is never shown again. */
export interface SignedIn {
  username: string;
  recovery_code?: string;
}

export const signIn = (action: 'login' | 'register', username: string, password: string) =>
  call<SignedIn>('POST', `auth/${action}`, { username, password });
/** Sets a new password with a recovery code; the answer holds the next code. */
export const recover = (username: string, code: string, new_password: string) =>
  call<SignedIn>('POST', 'auth/recover', { username, code, new_password });
export const changePassword = (password: string, new_password: string) =>
  call<SignedIn>('POST', 'auth/password', { password, new_password });
export const newRecoveryCode = (password: string) => call<SignedIn>('POST', 'auth/recovery-code', { password });
export const deleteAccount = (password: string) => call<null>('POST', 'auth/delete', { password });

export const signOut = () => call<null>('POST', 'auth/logout');
export const fetchState = () => call<unknown>('GET', 'state');
export const putState = (state: object, keepalive = false) => call<null>('PUT', 'state', state, keepalive);
export const fetchGames = () => call<SavedRecord[]>('GET', 'games');
export const putGame = ({ id, ...game }: FinishedGame) => call<null>('PUT', `games/${id}`, game);
