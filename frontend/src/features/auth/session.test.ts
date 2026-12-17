import { describe, expect, it, vi } from 'vite-plus/test';
import { ApiError } from '@/api/errors';
import { createAuthSession, safeReturnPath, type AuthApi, type LoginUser } from './session';

const loginUser: LoginUser = {
  id: 7,
  username: 'alice',
  nickname: 'Alice',
  password_initialized: false,
  perms: [],
  roles: ['user'],
};

function makeApi(overrides: Partial<AuthApi> = {}): AuthApi {
  return {
    getCurrentUser: vi.fn(async () => {
      throw new ApiError(401, 'AUTH_UNAUTHORIZED');
    }),
    login: vi.fn(async () => loginUser),
    register: vi.fn(async () => undefined),
    logout: vi.fn(async () => undefined),
    firstPassword: vi.fn(async () => undefined),
    changePassword: vi.fn(async () => undefined),
    ...overrides,
  };
}

describe('auth session', () => {
  it('treats only unauthorized session reads as anonymous', async () => {
    const api = makeApi({
      getCurrentUser: vi.fn(async () => {
        throw new TypeError('offline');
      }),
    });
    const session = createAuthSession(api);
    await session.initialize();
    expect(session.state.status).toBe('error');
    expect(session.state.error).toBe('network');

    const unauthorized = createAuthSession(makeApi());
    await unauthorized.initialize();
    expect(unauthorized.state.status).toBe('anonymous');
  });

  it('deduplicates concurrent session restoration and accepts retry', async () => {
    let resolveRead: ((value: never) => void) | undefined;
    const read = vi.fn(
      () =>
        new Promise<never>((resolve) => {
          resolveRead = resolve;
        }),
    );
    const session = createAuthSession(makeApi({ getCurrentUser: read }));
    const first = session.initialize();
    const second = session.initialize();
    expect(read).toHaveBeenCalledTimes(1);
    resolveRead?.(loginUser as never);
    await Promise.all([first, second]);
    expect(session.state.status).toBe('authenticated');
  });

  it('keeps the login summary if profile hydration fails', async () => {
    const api = makeApi({
      login: vi.fn(async () => loginUser),
      getCurrentUser: vi.fn(async () => {
        throw new TypeError('offline');
      }),
    });
    const session = createAuthSession(api);
    await session.login({ username: 'alice', password: 'secret' });
    expect(session.state.status).toBe('authenticated');
    expect(session.state.user?.username).toBe('alice');
  });

  it('clears local identity after logout even when server revocation is unconfirmed', async () => {
    const session = createAuthSession(
      makeApi({
        login: vi.fn(async () => loginUser),
        logout: vi.fn(async () => {
          throw new TypeError('offline');
        }),
      }),
    );
    await session.login({ username: 'alice', password: 'secret' });
    expect(await session.logout()).toBe(false);
    expect(session.state.status).toBe('anonymous');
    expect(session.state.user).toBeNull();
    expect(session.state.logoutUnconfirmed).toBe(true);
    expect(session.state.logoutPending).toBe(false);
  });

  it('preserves session for first password and clears it after normal password change', async () => {
    const session = createAuthSession(makeApi({ login: vi.fn(async () => loginUser) }));
    await session.login({ username: 'alice', password: 'secret' });
    await session.firstPassword({ new_password: 'strong-password' });
    expect(session.state.status).toBe('authenticated');
    expect(session.state.user?.password_initialized).toBe(true);
    await session.changePassword({ old_password: 'old', new_password: 'new' });
    expect(session.state.status).toBe('anonymous');
    expect(session.state.user).toBeNull();
  });
});

describe('safeReturnPath', () => {
  it('allows same-origin app paths and rejects external or malformed targets', () => {
    expect(safeReturnPath('/contests/2?tab=problems')).toBe('/contests/2?tab=problems');
    expect(safeReturnPath('//evil.test')).toBeNull();
    expect(safeReturnPath('https://evil.test')).toBeNull();
    expect(safeReturnPath('/\\evil.test')).toBeNull();
    expect(safeReturnPath('/\u0000bad')).toBeNull();
  });
});
