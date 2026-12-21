import type { components } from '@/api/generated/schema';
import { apiClient } from '@/api/client';
import { unwrap } from '@/api/errors';
import type { AuthApi, CurrentUser, LoginUser } from './session';

function requireData<T>(value: T | null | undefined): T {
  if (value == null) throw new Error('API response did not include data');
  return value;
}

export const authApi: AuthApi = {
  async getCurrentUser() {
    return requireData(unwrap<CurrentUser>(await apiClient.GET('/api/users/me')));
  },
  async login(input: components['schemas']['LoginRequest']) {
    return requireData(unwrap<LoginUser>(await apiClient.POST('/api/auth/login', { body: input })));
  },
  async register(input: components['schemas']['RegisterRequest']) {
    unwrap(await apiClient.POST('/api/auth/register', { body: input }));
  },
  async logout() {
    unwrap(await apiClient.POST('/api/auth/logout'));
  },
  async firstPassword(input: components['schemas']['FirstPasswordRequest']) {
    unwrap(await apiClient.PUT('/api/users/me/password/first', { body: input }));
  },
  async changePassword(input: components['schemas']['ChangePasswordRequest']) {
    unwrap(await apiClient.PUT('/api/users/me/password', { body: input }));
  },
};

export async function getRegistrationPolicy() {
  return requireData(
    unwrap<components['schemas']['RegistrationPolicy']>(
      await apiClient.GET('/api/auth/registration-policy', { cache: 'no-store' }),
    ),
  );
}
