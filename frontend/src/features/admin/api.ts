import { apiClient } from '@/api/client';
import { unwrap } from '@/api/errors';
import type { components, operations } from '@/api/generated/schema';

type Schemas = components['schemas'];
export type AdminUser = Schemas['AdminUserDto'];
export type NewUser = Schemas['AdminCreateUserRequest'];
export type UserUpdate = Schemas['AdminUpdateUserRequest'];
export type UserImport = Schemas['BatchImportUsersRequest'];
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

export async function listUsers(page: number, pageSize: number, keyword?: string) {
  return required(
    unwrap(
      await apiClient.GET('/api/admin/users', {
        params: { query: { page, page_size: pageSize, keyword } },
      }),
    ),
  );
}

export async function createUser(body: NewUser) {
  return required(unwrap(await apiClient.POST('/api/admin/users', { body })));
}

export async function updateUser(id: number, body: UserUpdate) {
  return required(
    unwrap(
      await apiClient.PUT('/api/admin/users/{id}', {
        params: { path: { id } },
        body,
      }),
    ),
  );
}

export async function importUsers(body: UserImport) {
  return required(unwrap(await apiClient.POST('/api/admin/users/import', { body })));
}

export async function listRoles() {
  return required(unwrap(await apiClient.GET('/api/admin/roles')));
}

export async function replaceUserRoles(id: number, roleIds: number[]) {
  unwrap(
    await apiClient.PUT('/api/admin/users/{id}/roles', {
      params: { path: { id } },
      body: { role_ids: roleIds },
    }),
  );
}

export async function listPermissions() {
  return required(unwrap(await apiClient.GET('/api/admin/permissions')));
}

export async function rolePermissions(id: number) {
  return required(
    unwrap(
      await apiClient.GET('/api/admin/roles/{id}/permissions', {
        params: { path: { id } },
      }),
    ),
  );
}

export async function replaceRolePermissions(id: number, permissionIds: number[]) {
  return required(
    unwrap(
      await apiClient.PUT('/api/admin/roles/{id}/permissions', {
        params: { path: { id } },
        body: { permission_ids: permissionIds },
      }),
    ),
  );
}

export async function listRoleMembers(id: number, page: number, size: number) {
  return required(
    unwrap(
      await apiClient.GET('/api/admin/roles/{id}/users', {
        params: { path: { id }, query: { page, page_size: size } },
      }),
    ),
  );
}

export async function listIpStrategies(query: IpStrategyQuery) {
  return required(unwrap(await apiClient.GET('/api/admin/ip-strategies', { params: { query } })));
}

export async function getIpStrategy(id: number) {
  return unwrap(
    await apiClient.GET('/api/admin/users/{id}/ip-strategy', {
      params: { path: { id } },
    }),
  );
}

export async function saveIpStrategy(id: number, body: IpStrategyWrite) {
  return required(
    unwrap(
      await apiClient.PUT('/api/admin/users/{id}/ip-strategy', {
        params: { path: { id } },
        body,
      }),
    ),
  );
}

export async function parseIpImport(body: IpImport) {
  return required(unwrap(await apiClient.POST('/api/admin/ip-strategies/import/parse', { body })));
}

export async function importIpStrategies(body: IpImport) {
  return required(unwrap(await apiClient.POST('/api/admin/ip-strategies/import', { body })));
}

export async function listOnlineUsers(page: number, size: number): Promise<OnlineUsersPage> {
  return required(
    unwrap(
      await apiClient.GET('/api/admin/online-users', {
        params: { query: { page, page_size: size } },
      }),
    ),
  );
}

export async function kickUser(userId: number) {
  unwrap(
    await apiClient.DELETE('/api/admin/online-users/{user_id}', {
      params: { path: { user_id: userId } },
    }),
  );
}

export async function listLoginLogs(query: LoginLogQuery) {
  return required(unwrap(await apiClient.GET('/api/admin/login-logs', { params: { query } })));
}

export async function getLoginLogStats() {
  return required(unwrap(await apiClient.GET('/api/admin/login-logs/stats')));
}
