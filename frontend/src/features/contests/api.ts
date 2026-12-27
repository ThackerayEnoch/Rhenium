import { apiClient, type ApiClient } from '@/api/client';
import { unwrap } from '@/api/errors';
import type { components, operations } from '@/api/generated/schema';

type Schemas = components['schemas'];
export type Contest = Schemas['ContestOverviewDto'];
export type ContestRow = Schemas['ContestListItemDto'];
export type ContestProblem = Schemas['ContestProblemDetailDto'];
export type ContestLineupEntry = Schemas['ContestProblemDto'];
export type ContestAnnouncement = Schemas['ContestAnnouncementDto'];
export type ContestAnnouncementWrite = Schemas['SaveContestAnnouncementRequest'];
export type ClarificationThread = Schemas['ClarificationThreadDto'];
export type ClarificationMessage = Schemas['ClarificationMessageDto'];
export type ClarificationDetail = Schemas['ClarificationDetailDto'];
export type ContestHallQuery = NonNullable<operations['hall']['parameters']['query']>;
export type ClarificationQuery = NonNullable<
  operations['list_clarifications']['parameters']['query']
>;

function required<T>(data: T | null | undefined): T {
  if (data == null) throw new Error('API response did not include data');
  return data;
}

export async function listContests(query: ContestHallQuery, client: ApiClient = apiClient) {
  return required(unwrap(await client.GET('/api/contests', { params: { query } })));
}

export async function getContest(id: number, client: ApiClient = apiClient) {
  return required(unwrap(await client.GET('/api/contests/{id}', { params: { path: { id } } })));
}

export async function joinContest(
  id: number,
  body: Schemas['JoinContestRequest'],
  client: ApiClient = apiClient,
) {
  unwrap(await client.POST('/api/contests/{id}/join', { params: { path: { id } }, body }));
}

export async function getLineup(id: number, client: ApiClient = apiClient) {
  return required(
    unwrap(await client.GET('/api/contests/{id}/problems', { params: { path: { id } } })),
  );
}

export async function getContestProblemStatistics(id: number, client: ApiClient = apiClient) {
  return required(
    unwrap(
      await client.GET('/api/contests/{id}/problems/statistics', { params: { path: { id } } }),
    ),
  );
}

export async function getContestProblem(id: number, seq: number, client: ApiClient = apiClient) {
  return required(
    unwrap(
      await client.GET('/api/contests/{id}/problems/{seq}', { params: { path: { id, seq } } }),
    ),
  );
}

export async function getContestRank(id: number, client: ApiClient = apiClient) {
  return required(
    unwrap(await client.GET('/api/contests/{id}/rank', { params: { path: { id } } })),
  );
}

export async function getAnnouncements(id: number, client: ApiClient = apiClient) {
  return required(
    unwrap(await client.GET('/api/contests/{id}/announcements', { params: { path: { id } } })),
  );
}

export async function createContestAnnouncement(
  id: number,
  body: ContestAnnouncementWrite,
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.POST('/api/admin/contests/{id}/announcements', {
        params: { path: { id } },
        body,
      }),
    ),
  );
}

export async function updateContestAnnouncement(
  id: number,
  announcementId: number,
  body: ContestAnnouncementWrite,
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.PUT('/api/admin/contests/{id}/announcements/{announcement_id}', {
        params: { path: { id, announcement_id: announcementId } },
        body,
      }),
    ),
  );
}

export async function deleteContestAnnouncement(
  id: number,
  announcementId: number,
  client: ApiClient = apiClient,
) {
  unwrap(
    await client.DELETE('/api/admin/contests/{id}/announcements/{announcement_id}', {
      params: { path: { id, announcement_id: announcementId } },
    }),
  );
}

export async function setClarificationStatus(
  id: number,
  threadId: number,
  status: number,
  client: ApiClient = apiClient,
) {
  unwrap(
    await client.PUT('/api/admin/contests/{id}/clarifications/{thread_id}/status', {
      params: { path: { id, thread_id: threadId } },
      body: { status },
    }),
  );
}

export async function listClarifications(
  id: number,
  query: ClarificationQuery,
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.GET('/api/contests/{id}/clarifications', { params: { path: { id }, query } }),
    ),
  );
}

export async function createClarification(
  id: number,
  body: Schemas['CreateClarificationRequest'],
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.POST('/api/contests/{id}/clarifications', { params: { path: { id } }, body }),
    ),
  );
}

export async function getClarification(
  id: number,
  thread_id: number,
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.GET('/api/contests/{id}/clarifications/{thread_id}', {
        params: { path: { id, thread_id } },
      }),
    ),
  );
}

export async function replyClarification(
  id: number,
  thread_id: number,
  content: string,
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.POST('/api/contests/{id}/clarifications/{thread_id}/messages', {
        params: { path: { id, thread_id } },
        body: { content },
      }),
    ),
  );
}

export async function uploadClarificationImage(
  id: number,
  file: File,
  client: ApiClient = apiClient,
) {
  const body: Schemas['ContestImageUploadForm'] = { file: file.name };
  return required(
    unwrap(
      await client.POST('/api/contests/{id}/clarifications/images', {
        params: { path: { id } },
        body,
        bodySerializer: () => {
          const form = new FormData();
          form.append('file', file, file.name);
          return form;
        },
      }),
    ),
  );
}
