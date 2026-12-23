import { apiClient } from '@/api/client';
import { unwrap } from '@/api/errors';
import type { components, operations } from '@/api/generated/schema';

type Schemas = components['schemas'];
export type Contest = Schemas['ContestOverviewDto'];
export type ContestRow = Schemas['ContestListItemDto'];
export type ContestProblem = Schemas['ContestProblemDetailDto'];
export type ContestLineupEntry = Schemas['ContestProblemDto'];
export type ContestHallQuery = NonNullable<operations['hall']['parameters']['query']>;
export type ClarificationQuery = NonNullable<
  operations['list_clarifications']['parameters']['query']
>;

function required<T>(data: T | null | undefined): T {
  if (data == null) throw new Error('API response did not include data');
  return data;
}

export async function listContests(query: ContestHallQuery) {
  return required(unwrap(await apiClient.GET('/api/contests', { params: { query } })));
}

export async function getContest(id: number) {
  return required(unwrap(await apiClient.GET('/api/contests/{id}', { params: { path: { id } } })));
}

export async function joinContest(id: number, body: Schemas['JoinContestRequest']) {
  unwrap(await apiClient.POST('/api/contests/{id}/join', { params: { path: { id } }, body }));
}

export async function getLineup(id: number) {
  return required(
    unwrap(await apiClient.GET('/api/contests/{id}/problems', { params: { path: { id } } })),
  );
}

export async function getContestProblemStatistics(id: number) {
  return required(
    unwrap(
      await apiClient.GET('/api/contests/{id}/problems/statistics', { params: { path: { id } } }),
    ),
  );
}

export async function getContestProblem(id: number, seq: number) {
  return required(
    unwrap(
      await apiClient.GET('/api/contests/{id}/problems/{seq}', { params: { path: { id, seq } } }),
    ),
  );
}

export async function getContestRank(id: number) {
  return required(
    unwrap(await apiClient.GET('/api/contests/{id}/rank', { params: { path: { id } } })),
  );
}

export async function getAnnouncements(id: number) {
  return required(
    unwrap(await apiClient.GET('/api/contests/{id}/announcements', { params: { path: { id } } })),
  );
}

export async function listClarifications(id: number, query: ClarificationQuery) {
  return required(
    unwrap(
      await apiClient.GET('/api/contests/{id}/clarifications', { params: { path: { id }, query } }),
    ),
  );
}

export async function createClarification(id: number, body: Schemas['CreateClarificationRequest']) {
  return required(
    unwrap(
      await apiClient.POST('/api/contests/{id}/clarifications', { params: { path: { id } }, body }),
    ),
  );
}

export async function getClarification(id: number, thread_id: number) {
  return required(
    unwrap(
      await apiClient.GET('/api/contests/{id}/clarifications/{thread_id}', {
        params: { path: { id, thread_id } },
      }),
    ),
  );
}

export async function replyClarification(id: number, thread_id: number, content: string) {
  return required(
    unwrap(
      await apiClient.POST('/api/contests/{id}/clarifications/{thread_id}/messages', {
        params: { path: { id, thread_id } },
        body: { content },
      }),
    ),
  );
}
