import type { components } from '@/api/generated/schema';
import { apiClient, type ApiClient } from '@/api/client';
import { unwrap } from '@/api/errors';
import type { AuthApi, CurrentUser, LoginUser } from './session';

function requireData<T>(value: T | null | undefined): T {
  if (value == null) throw new Error('API response did not include data');
  return value;
}

export function createAuthApi(client: ApiClient) {
  return {
    async getCurrentUser() {
      return requireData(unwrap<CurrentUser>(await client.GET('/api/users/me')));
    },
    async login(input: components['schemas']['LoginRequest']) {
      return requireData(unwrap<LoginUser>(await client.POST('/api/auth/login', { body: input })));
    },
    async legacyLogin() {
      return requireData(
        unwrap<LoginUser>(await client.POST('/api/auth/login/legacy', { body: {} })),
      );
    },
    async register(input: components['schemas']['RegisterRequest']) {
      unwrap(await client.POST('/api/auth/register', { body: input }));
    },
    async logout() {
      unwrap(await client.POST('/api/auth/logout'));
    },
    async firstPassword(input: components['schemas']['FirstPasswordRequest']) {
      unwrap(await client.PUT('/api/users/me/password/first', { body: input }));
    },
    async changePassword(input: components['schemas']['ChangePasswordRequest']) {
      unwrap(await client.PUT('/api/users/me/password', { body: input }));
    },
  } satisfies AuthApi;
}

export const authApi = createAuthApi(apiClient);

export async function getRegistrationPolicy(client: ApiClient = apiClient) {
  return requireData(
    unwrap<components['schemas']['RegistrationPolicy']>(
      await client.GET('/api/auth/registration-policy', { cache: 'no-store' }),
    ),
  );
}
