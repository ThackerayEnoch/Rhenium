import { apiClient, type ApiClient } from '@/api/client';
import { unwrap } from '@/api/errors';
import type { components, operations } from '@/api/generated/schema';

type Schemas = components['schemas'];
export type AdminUser = Schemas['AdminUserDto'];
export type NewUser = Schemas['AdminCreateUserRequest'];
export type UserUpdate = Schemas['AdminUpdateUserRequest'];
export type UserImport = Schemas['BatchImportUsersRequest'];
export type UserImportConflictCheck = Schemas['BatchImportConflictCheckRequest'];
export type UserImportConflictCheckResponse = Schemas['BatchImportConflictCheckResponse'];
export type Role = Schemas['RoleDto'];
export type Permission = Schemas['PermissionDto'];
export type IpStrategy = Schemas['IpStrategyDto'];
export type IpStrategyListItem = Schemas['IpStrategyListItemDto'];
export type IpStrategyQuery = NonNullable<operations['list_ip_strategies']['parameters']['query']>;
export type IpStrategyWrite = Schemas['UpsertUserIpStrategyRequest'];
export type IpImport = Schemas['BatchIpStrategyImportRequest'];
export type OnlineUser = Schemas['OnlineUserDto'];
export type OnlineUsersPage = Schemas['OnlineUsersPageDto'];
export type LoginLogQuery = NonNullable<operations['list_login_logs']['parameters']['query']>;

function required<T>(data: T | null | undefined) {
  if (data == null) throw new Error('API response did not include data');
  return data;
}

export async function listUsers(
  page: number,
  pageSize: number,
  keyword?: string,
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.GET('/api/admin/users', {
        params: { query: { page, page_size: pageSize, keyword } },
      }),
    ),
  );
}

export async function createUser(body: NewUser, client: ApiClient = apiClient) {
  return required(unwrap(await client.POST('/api/admin/users', { body })));
}

export async function updateUser(id: number, body: UserUpdate, client: ApiClient = apiClient) {
  return required(
    unwrap(
      await client.PUT('/api/admin/users/{id}', {
        params: { path: { id } },
        body,
      }),
    ),
  );
}

export async function importUsers(body: UserImport, client: ApiClient = apiClient) {
  return required(unwrap(await client.POST('/api/admin/users/import', { body })));
}

export async function importUsersWithStatus(body: UserImport, client: ApiClient = apiClient) {
  const result = await client.POST('/api/admin/users/import', { body });
  return {
    status: result.response.status,
    data: required(unwrap(result)),
  };
}

export async function checkImportUsers(
  body: UserImportConflictCheck,
  client: ApiClient = apiClient,
): Promise<UserImportConflictCheckResponse> {
  return required(
    unwrap(await client.POST('/api/admin/users/import/check', { body, cache: 'no-store' })),
  );
}

export async function getDefaultPassword(client: ApiClient = apiClient) {
  return required(
    unwrap(await client.GET('/api/admin/users/default-password', { cache: 'no-store' })),
  );
}

export async function listRoles(client: ApiClient = apiClient) {
  return required(unwrap(await client.GET('/api/admin/roles')));
}

export async function replaceUserRoles(
  id: number,
  roleIds: number[],
  client: ApiClient = apiClient,
) {
  unwrap(
    await client.PUT('/api/admin/users/{id}/roles', {
      params: { path: { id } },
      body: { role_ids: roleIds },
    }),
  );
}

export async function listPermissions(client: ApiClient = apiClient) {
  return required(unwrap(await client.GET('/api/admin/permissions')));
}

export async function rolePermissions(id: number, client: ApiClient = apiClient) {
  return required(
    unwrap(
      await client.GET('/api/admin/roles/{id}/permissions', {
        params: { path: { id } },
      }),
    ),
  );
}

export async function replaceRolePermissions(
  id: number,
  permissionIds: number[],
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.PUT('/api/admin/roles/{id}/permissions', {
        params: { path: { id } },
        body: { permission_ids: permissionIds },
      }),
    ),
  );
}

export async function listRoleMembers(
  id: number,
  page: number,
  size: number,
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.GET('/api/admin/roles/{id}/users', {
        params: { path: { id }, query: { page, page_size: size } },
      }),
    ),
  );
}

export async function listIpStrategies(query: IpStrategyQuery, client: ApiClient = apiClient) {
  return required(unwrap(await client.GET('/api/admin/ip-strategies', { params: { query } })));
}

export async function getIpStrategy(id: number, client: ApiClient = apiClient) {
  return unwrap(
    await client.GET('/api/admin/users/{id}/ip-strategy', {
      params: { path: { id } },
    }),
  );
}

export async function saveIpStrategy(
  id: number,
  body: IpStrategyWrite,
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.PUT('/api/admin/users/{id}/ip-strategy', {
        params: { path: { id } },
        body,
      }),
    ),
  );
}

export async function parseIpImport(body: IpImport, client: ApiClient = apiClient) {
  return required(unwrap(await client.POST('/api/admin/ip-strategies/import/parse', { body })));
}

export async function importIpStrategies(body: IpImport, client: ApiClient = apiClient) {
  return required(unwrap(await client.POST('/api/admin/ip-strategies/import', { body })));
}

export async function listOnlineUsers(
  page: number,
  size: number,
  client: ApiClient = apiClient,
): Promise<OnlineUsersPage> {
  return required(
    unwrap(
      await client.GET('/api/admin/online-users', {
        params: { query: { page, page_size: size } },
      }),
    ),
  );
}

export async function kickUser(userId: number, client: ApiClient = apiClient) {
  unwrap(
    await client.DELETE('/api/admin/online-users/{user_id}', {
      params: { path: { user_id: userId } },
    }),
  );
}

export async function listLoginLogs(query: LoginLogQuery, client: ApiClient = apiClient) {
  return required(unwrap(await client.GET('/api/admin/login-logs', { params: { query } })));
}

export async function getLoginLogStats(client: ApiClient = apiClient) {
  return required(unwrap(await client.GET('/api/admin/login-logs/stats')));
}
