import { apiClient } from '@/api/client';
import { unwrap } from '@/api/errors';
import type { components, operations } from '@/api/generated/schema';

type Schemas = components['schemas'];
export type AdminContestQuery = NonNullable<operations['admin_list']['parameters']['query']>;
export type AdminContest = Schemas['ContestListItemDto'];
export type AdminContestDetail = Schemas['AdminContestDetailDto'];
export type ContestWrite = Schemas['SaveContestRequest'];
export type ContestCreate = Schemas['CreateContestRequest'];
export type ContestRosterUser = Schemas['ContestUserDto'];

function required<T>(data: T | null | undefined): T {
  if (data == null) throw new Error('API response did not include data');
  return data;
}

export async function listAdminContests(query: AdminContestQuery) {
  return required(unwrap(await apiClient.GET('/api/admin/contests', { params: { query } })));
}

export async function getAdminContest(id: number) {
  return required(
    unwrap(await apiClient.GET('/api/admin/contests/{id}', { params: { path: { id } } })),
  );
}

export async function createAdminContest(body: ContestCreate) {
  return required(unwrap(await apiClient.POST('/api/admin/contests', { body })));
}

export async function updateAdminContest(id: number, body: ContestWrite) {
  unwrap(await apiClient.PUT('/api/admin/contests/{id}', { params: { path: { id } }, body }));
}

export async function resolveContestUsers(body: Schemas['ResolveContestUsersRequest']) {
  return required(unwrap(await apiClient.POST('/api/admin/contests/users/resolve', { body })));
}

export async function listContestParticipants(id: number) {
  return required(
    unwrap(
      await apiClient.GET('/api/admin/contests/{id}/participants', { params: { path: { id } } }),
    ),
  );
}

export async function addContestParticipants(id: number, user_ids: number[]) {
  unwrap(
    await apiClient.POST('/api/admin/contests/{id}/participants', {
      params: { path: { id } },
      body: { user_ids },
    }),
  );
}

export async function removeContestParticipant(id: number, userId: number) {
  unwrap(
    await apiClient.DELETE('/api/admin/contests/{id}/participants/{user_id}', {
      params: { path: { id, user_id: userId } },
    }),
  );
}

export async function replaceContestCollaborators(id: number, user_ids: number[]) {
  unwrap(
    await apiClient.PUT('/api/admin/contests/{id}/collaborators', {
      params: { path: { id } },
      body: { user_ids },
    }),
  );
}

export async function getContestStatistics(id: number) {
  return required(
    unwrap(
      await apiClient.GET('/api/admin/contests/{id}/statistics', { params: { path: { id } } }),
    ),
  );
}

export async function getContestStudentStatistics(id: number, page: number, pageSize: number) {
  return required(
    unwrap(
      await apiClient.GET('/api/admin/contests/{id}/statistics/students', {
        params: { path: { id }, query: { page, page_size: pageSize } },
        cache: 'no-store',
      }),
    ),
  );
}

export async function uploadContestImage(file: File) {
  return required(
    unwrap(
      await apiClient.POST('/api/admin/uploads/contest', {
        body: { file: file.name },
        bodySerializer: () => {
          const form = new FormData();
          form.append('file', file);
          return form;
        },
      }),
    ),
  );
}
