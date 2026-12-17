import { inject, type InjectionKey } from 'vue';
import type { AuthSession } from './session';

export const authSessionKey: InjectionKey<AuthSession> = Symbol('rhenium-auth-session');

export function useAuthSession(): AuthSession {
  const session = inject(authSessionKey);
  if (!session) throw new Error('Auth session was not provided');
  return session;
}
