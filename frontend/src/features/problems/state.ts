import type { LocationQuery, Router } from 'vue-router';
import type { ProblemListQuery } from './api';

export const PROBLEM_PAGE_SIZE = 30;

function positiveInteger(value: unknown, fallback: number): number {
  const parsed = Number(value);
  return Number.isSafeInteger(parsed) && parsed > 0 ? parsed : fallback;
}

export function problemQueryFromRoute(query: LocationQuery): ProblemListQuery {
  const keyword = typeof query.keyword === 'string' ? query.keyword.trim() : '';
  const tag = positiveInteger(query.tag_id, 0);
  return {
    page: positiveInteger(query.page, 1),
    page_size: PROBLEM_PAGE_SIZE,
    ...(keyword ? { keyword } : {}),
    ...(tag ? { tag_id: tag } : {}),
  };
}

export function problemRouteQuery(input: Pick<ProblemListQuery, 'page' | 'keyword' | 'tag_id'>) {
  return {
    ...(input.page > 1 ? { page: String(input.page) } : {}),
    ...(input.keyword ? { keyword: input.keyword } : {}),
    ...(input.tag_id ? { tag_id: String(input.tag_id) } : {}),
  };
}

export function lastProblemPage(total: number, pageSize = PROBLEM_PAGE_SIZE): number {
  return Math.max(1, Math.ceil(total / pageSize));
}

export function randomProblemPage(total: number, pageSize = PROBLEM_PAGE_SIZE): number {
  return total > 0 ? Math.floor(Math.random() * lastProblemPage(total, pageSize)) + 1 : 0;
}

export async function replaceProblemQuery(
  router: Router,
  input: Pick<ProblemListQuery, 'page' | 'keyword' | 'tag_id'>,
) {
  return router.push({ query: problemRouteQuery(input) });
}
