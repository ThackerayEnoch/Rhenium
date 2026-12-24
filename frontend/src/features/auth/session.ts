import { reactive } from 'vue';
import type { components } from '@/api/generated/schema';
import { ApiError } from '@/api/errors';

export type CurrentUser = components['schemas']['CurrentUserDto'];
export type LoginUser = components['schemas']['LoginUserDto'];
export type AuthUser = CurrentUser | LoginUser;
export type AuthStatus =
  | 'unknown'
  | 'loading'
  | 'anonymous'
  | 'authenticated'
  | 'first-password'
  | 'error';

function requiresFirstPassword(error: unknown): boolean {
  return (
    error instanceof ApiError &&
    error.status === 403 &&
    error.code === 'AUTH_FIRST_PASSWORD_REQUIRED'
  );
}

export interface AuthApi {
  getCurrentUser: () => Promise<CurrentUser>;
  login: (input: components['schemas']['LoginRequest']) => Promise<LoginUser>;
  legacyLogin?: () => Promise<LoginUser>;
  register: (input: components['schemas']['RegisterRequest']) => Promise<void>;
  logout: () => Promise<void>;
  firstPassword: (input: components['schemas']['FirstPasswordRequest']) => Promise<void>;
  changePassword: (input: components['schemas']['ChangePasswordRequest']) => Promise<void>;
}

export function createAuthSession(api: AuthApi) {
  const state = reactive<{
    status: AuthStatus;
    user: AuthUser | null;
    error: 'network' | null;
    logoutUnconfirmed: boolean;
    logoutPending: boolean;
  }>({
    status: 'unknown',
    user: null,
    error: null,
    logoutUnconfirmed: false,
    logoutPending: false,
  });

  let requestVersion = 0;
  let bootVersion: number | undefined;
  let initialization: Promise<void> | undefined;
  let disposed = false;

  async function initialize(force = false): Promise<void> {
    if (
      disposed ||
      state.status === 'authenticated' ||
      state.status === 'anonymous' ||
      state.status === 'first-password'
    )
      return;
    if (initialization && !force) return initialization;

    const version = ++requestVersion;
    state.status = 'loading';
    state.error = null;
    bootVersion = version;
    initialization = (async () => {
      try {
        const user = await api.getCurrentUser();
        if (requestVersion !== version) return;
        state.user = user;
        state.status = 'authenticated';
      } catch (error) {
        if (requestVersion !== version) return;
        state.user = null;
        if (requiresFirstPassword(error)) {
          state.status = 'first-password';
        } else if (error instanceof ApiError && error.status === 401) {
          state.status = 'anonymous';
          state.error = null;
        } else {
          state.status = 'error';
          state.error = 'network';
        }
      }
    })().finally(() => {
      if (requestVersion === version) initialization = undefined;
      if (bootVersion === version) bootVersion = undefined;
    });
    return initialization;
  }

  async function startLogin(loadSummary: () => Promise<LoginUser>): Promise<boolean> {
    if (disposed) return false;
    if (state.logoutPending) throw new Error('Logout is still in progress');
    const version = ++requestVersion;
    initialization = undefined;
    state.status = 'loading';
    state.error = null;
    state.logoutUnconfirmed = false;
    try {
      const summary = await loadSummary();
      if (requestVersion !== version) return false;
      if (summary.first_password_required) {
        state.user = null;
        state.status = 'first-password';
        return true;
      }
      state.user = summary;
      state.status = 'authenticated';
      // Hydrate the full current-user record, but retain the valid login summary if this read fails.
      try {
        const current = await api.getCurrentUser();
        if (requestVersion === version) state.user = current;
      } catch (error) {
        if (requestVersion === version && requiresFirstPassword(error)) {
          state.user = null;
          state.status = 'first-password';
        }
      }
      return requestVersion === version;
    } catch (error) {
      if (requestVersion === version) {
        state.status = 'anonymous';
        state.user = null;
        throw error;
      }
      return false;
    }
  }

  function login(input: components['schemas']['LoginRequest']) {
    return startLogin(() => api.login(input));
  }

  function legacyLogin() {
    return startLogin(() => {
      if (!api.legacyLogin) throw new Error('Legacy login is unavailable');
      return api.legacyLogin();
    });
  }

  function setFirstPasswordRequired() {
    if (state.status === 'first-password') return false;
    ++requestVersion;
    initialization = undefined;
    state.user = null;
    state.error = null;
    state.status = 'first-password';
    return true;
  }

  function invalidateSession(): void {
    ++requestVersion;
    initialization = undefined;
    state.status = 'anonymous';
    state.user = null;
    state.error = null;
  }

  async function register(input: components['schemas']['RegisterRequest']): Promise<void> {
    await api.register(input);
  }

  async function logout(): Promise<boolean> {
    ++requestVersion;
    initialization = undefined;
    state.status = 'anonymous';
    state.user = null;
    state.error = null;
    state.logoutUnconfirmed = false;
    state.logoutPending = true;
    const version = requestVersion;
    try {
      await api.logout();
      if (requestVersion === version) state.logoutPending = false;
      return true;
    } catch {
      if (requestVersion === version) {
        state.logoutPending = false;
        state.logoutUnconfirmed = true;
      }
      return false;
    }
  }

  async function firstPassword(
    input: components['schemas']['FirstPasswordRequest'],
  ): Promise<boolean> {
    if (disposed) return false;
    const restricted = state.status === 'first-password';
    if (!restricted && (state.status !== 'authenticated' || !state.user)) {
      throw new Error('Authentication required');
    }
    const version = restricted ? ++requestVersion : requestVersion;
    await api.firstPassword(input);
    if (requestVersion !== version) return false;
    if (restricted) invalidateSession();
    else if (state.user) state.user.password_initialized = true;
    return true;
  }

  async function changePassword(
    input: components['schemas']['ChangePasswordRequest'],
  ): Promise<boolean> {
    if (disposed) return false;
    const version = ++requestVersion;
    await api.changePassword(input);
    if (requestVersion !== version) return false;
    invalidateSession();
    return true;
  }

  function dispose() {
    disposed = true;
    ++requestVersion;
    initialization = undefined;
  }

  return {
    state,
    initialize,
    login,
    legacyLogin,
    generation: () => requestVersion,
    isInitializing: () => bootVersion === requestVersion,
    setFirstPasswordRequired,
    dispose,
    register,
    logout,
    invalidateSession,
    firstPassword,
    changePassword,
  };
}

export type AuthSession = ReturnType<typeof createAuthSession>;

export function safeReturnPath(value: unknown): string | null {
  if (typeof value !== 'string' || !value.startsWith('/') || value.startsWith('//')) return null;
  if (
    [...value].some((character) => {
      const code = character.charCodeAt(0);
      return character === '\\' || code < 0x20 || code === 0x7f;
    })
  )
    return null;
  try {
    const parsed = new URL(value, 'https://rhenium.invalid');
    if (parsed.origin !== 'https://rhenium.invalid') return null;
    return `${parsed.pathname}${parsed.search}${parsed.hash}`;
  } catch {
    return null;
  }
}
