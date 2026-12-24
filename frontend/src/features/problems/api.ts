import type { components } from '@/api/generated/schema';
import { apiClient, type ApiClient } from '@/api/client';
import { unwrap } from '@/api/errors';

export type ProblemListItem = components['schemas']['ProblemListItemDto'];
export type ProblemPage = components['schemas']['ProblemPageDto'];
export type ProblemDetail = components['schemas']['ProblemDetailDto'];
export type ProblemStatistics = components['schemas']['ProblemStatisticsDto'];
export type ProblemExample = components['schemas']['ProblemExampleDto'];
export type ProblemTag = components['schemas']['TagDto'];

function requireData<T>(value: T | null | undefined): T {
  if (value == null) throw new Error('API response did not include data');
  return value;
}

export interface ProblemListQuery {
  page: number;
  page_size: number;
  keyword?: string;
  tag_id?: number;
}

export async function listProblems(
  query: ProblemListQuery,
  client: ApiClient = apiClient,
): Promise<ProblemPage> {
  return requireData(
    unwrap<ProblemPage>(
      await client.GET('/api/problems', {
        params: {
          query: {
            page: query.page,
            page_size: query.page_size,
            keyword: query.keyword || undefined,
            tag_id: query.tag_id,
          },
        },
      }),
    ),
  );
}

export async function getProblem(
  id: number,
  client: ApiClient = apiClient,
): Promise<ProblemDetail> {
  return requireData(
    unwrap<ProblemDetail>(await client.GET('/api/problems/{id}', { params: { path: { id } } })),
  );
}

export async function getProblemStatistics(
  id: number,
  client: ApiClient = apiClient,
): Promise<ProblemStatistics> {
  return requireData(
    unwrap(await client.GET('/api/problems/{id}/statistics', { params: { path: { id } } })),
  );
}

export async function listProblemTags(
  keyword?: string,
  client: ApiClient = apiClient,
): Promise<ProblemTag[]> {
  return requireData(
    unwrap<ProblemTag[]>(
      await client.GET('/api/tags', { params: { query: { keyword: keyword || undefined } } }),
    ),
  );
}
