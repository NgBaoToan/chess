import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError, probe, putGame, recover, signIn } from '../src/account';

const respond = (body: string, status = 200, type = 'application/json') =>
  vi.fn(async (_url: URL, _init: RequestInit) => new Response(body, { status, headers: { 'content-type': type } }));

beforeEach(() => vi.stubGlobal('document', { baseURI: 'https://example.test/chess/' }));
afterEach(() => vi.unstubAllGlobals());

describe('probe', () => {
  it('recognises hosts without accounts', async () => {
    vi.stubGlobal('fetch', respond('Not found', 404, 'text/html'));
    expect(await probe()).toEqual({ kind: 'none' });
    vi.stubGlobal('fetch', respond('<!doctype html>', 200, 'text/html'));
    expect(await probe()).toEqual({ kind: 'none' });
  });
  it('tells signed in, signed out and unreachable apart', async () => {
    vi.stubGlobal('fetch', respond('{"user":{"username":"alice"}}'));
    expect(await probe()).toEqual({ kind: 'signed-in', username: 'alice' });
    vi.stubGlobal('fetch', respond('{"user":null}'));
    expect(await probe()).toEqual({ kind: 'signed-out' });
    vi.stubGlobal('fetch', respond('', 502, 'text/plain'));
    expect(await probe()).toEqual({ kind: 'offline' });
    vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('offline')));
    expect(await probe()).toEqual({ kind: 'offline' });
  });
});

describe('requests', () => {
  it('stay under the path the app is served from', async () => {
    const f = respond('null');
    vi.stubGlobal('fetch', f);
    await putGame({ id: 'abc', mode: 'ai', human: 'w', level: 1, start_fen: '', moves: [], code: 'resign', result: '0-1' });
    expect(String(f.mock.calls[0][0])).toBe('https://example.test/chess/api/games/abc');
    expect(JSON.parse(String(f.mock.calls[0][1].body))).not.toHaveProperty('id');
  });
  it('pass on a new recovery code', async () => {
    const f = respond('{"username":"alice","recovery_code":"AAAA-BBBB"}');
    vi.stubGlobal('fetch', f);
    expect(await recover('alice', 'OLD', 'battery staple')).toEqual({ username: 'alice', recovery_code: 'AAAA-BBBB' });
    expect(JSON.parse(String(f.mock.calls[0][1].body))).toEqual({
      username: 'alice',
      code: 'OLD',
      new_password: 'battery staple',
    });
  });
  it('surface the server error code', async () => {
    vi.stubGlobal('fetch', respond('{"error":"wrong-credentials"}', 401));
    const e = await signIn('login', 'a', 'b').catch((x: unknown) => x);
    expect(e).toBeInstanceOf(ApiError);
    expect(e).toMatchObject({ code: 'wrong-credentials', status: 401 });
  });
});
