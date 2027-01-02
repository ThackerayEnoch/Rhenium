import { apiClient, type ApiClient } from '@/api/client';
import { unwrap } from '@/api/errors';
import type { components, operations } from '@/api/generated/schema';

type Schemas = components['schemas'];
export type AdminContestQuery = NonNullable<operations['admin_list']['parameters']['query']>;
export type AdminContest = Schemas['ContestListItemDto'];
export type AdminContestDetail = Schemas['AdminContestDetailDto'];
export type ContestWrite = Schemas['SaveContestRequest'];
export type ContestCreate = Schemas['CreateContestRequest'];
export type ContestRosterUser = Schemas['ContestUserDto'];
export type ContestSubmissionExportScope = Schemas['ContestSubmissionExportScope'];

function required<T>(data: T | null | undefined): T {
  if (data == null) throw new Error('API response did not include data');
  return data;
}

export async function listAdminContests(query: AdminContestQuery, client: ApiClient = apiClient) {
  return required(unwrap(await client.GET('/api/admin/contests', { params: { query } })));
}

export async function getAdminContest(id: number, client: ApiClient = apiClient) {
  return required(
    unwrap(await client.GET('/api/admin/contests/{id}', { params: { path: { id } } })),
  );
}

export async function createAdminContest(body: ContestCreate, client: ApiClient = apiClient) {
  return required(unwrap(await client.POST('/api/admin/contests', { body })));
}

export async function updateAdminContest(
  id: number,
  body: ContestWrite,
  client: ApiClient = apiClient,
) {
  unwrap(await client.PUT('/api/admin/contests/{id}', { params: { path: { id } }, body }));
}

export async function resolveContestUsers(
  body: Schemas['ResolveContestUsersRequest'],
  client: ApiClient = apiClient,
) {
  return required(unwrap(await client.POST('/api/admin/contests/users/resolve', { body })));
}

export async function listContestParticipants(id: number, client: ApiClient = apiClient) {
  return required(
    unwrap(await client.GET('/api/admin/contests/{id}/participants', { params: { path: { id } } })),
  );
}

export async function addContestParticipants(
  id: number,
  user_ids: number[],
  client: ApiClient = apiClient,
) {
  unwrap(
    await client.POST('/api/admin/contests/{id}/participants', {
      params: { path: { id } },
      body: { user_ids },
    }),
  );
}

export async function removeContestParticipant(
  id: number,
  userId: number,
  client: ApiClient = apiClient,
) {
  unwrap(
    await client.DELETE('/api/admin/contests/{id}/participants/{user_id}', {
      params: { path: { id, user_id: userId } },
    }),
  );
}

export async function removeContestParticipants(
  id: number,
  user_ids: number[],
  client: ApiClient = apiClient,
) {
  unwrap(
    await client.POST('/api/admin/contests/{id}/participants/batch-remove', {
      params: { path: { id } },
      body: { user_ids },
    }),
  );
}

export async function replaceContestCollaborators(
  id: number,
  user_ids: number[],
  client: ApiClient = apiClient,
) {
  unwrap(
    await client.PUT('/api/admin/contests/{id}/collaborators', {
      params: { path: { id } },
      body: { user_ids },
    }),
  );
}

export async function getContestStatistics(id: number, client: ApiClient = apiClient) {
  return required(
    unwrap(await client.GET('/api/admin/contests/{id}/statistics', { params: { path: { id } } })),
  );
}

export async function getContestStudentStatistics(
  id: number,
  page: number,
  pageSize: number,
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.GET('/api/admin/contests/{id}/statistics/students', {
        params: { path: { id }, query: { page, page_size: pageSize } },
        cache: 'no-store',
      }),
    ),
  );
}

export async function exportContestSubmissions(
  id: number,
  scope: ContestSubmissionExportScope,
  options: { signal?: AbortSignal; client?: ApiClient } = {},
): Promise<Blob> {
  const client = options.client ?? apiClient;
  const result = await client.GET('/api/admin/contests/{id}/submissions/export', {
    params: { path: { id }, query: { scope } },
    parseAs: 'blob',
    cache: 'no-store',
    signal: options.signal,
  });
  if (!result.response.ok) {
    unwrap({ response: result.response, error: result.error });
  }
  if (result.data instanceof Blob) return result.data;
  throw new Error('Missing contest submissions archive');
}

export async function uploadContestImage(file: File, client: ApiClient = apiClient) {
  return required(
    unwrap(
      await client.POST('/api/admin/uploads/contest', {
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
