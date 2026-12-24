import { apiClient, type ApiClient } from '@/api/client';
import { unwrap } from '@/api/errors';
import type { components, operations } from '@/api/generated/schema';

type Schemas = components['schemas'];
export type AdminProblem = Schemas['AdminProblemDetailDto'];
export type AdminProblemRow = Schemas['AdminProblemListItemDto'];
export type ProblemRow = Schemas['ProblemListItemDto'];
export type ProblemWrite = Schemas['ProblemWrite'];
export type ProblemQuery = NonNullable<operations['problem_list_admin']['parameters']['query']>;
export type AdminTag = Schemas['AdminTagDto'];
export type TagWrite = Schemas['TagWrite'];
export type RejudgeScope = Schemas['RejudgeScope'];
export type Testcase = Schemas['TestcaseDto'];
export type TestcasePreview = Schemas['TestcasePreviewDto'];
export type TestcaseWrite = Schemas['TestcaseWrite'];
export type TestcaseUpdate = Schemas['TestcaseUpdate'];

function required<T>(data: T | null | undefined): T {
  if (data == null) throw new Error('API response did not include data');
  return data;
}

export async function listAdminProblems(query: ProblemQuery, client: ApiClient = apiClient) {
  return required(unwrap(await client.GET('/api/admin/problems', { params: { query } })));
}

export async function getAdminProblem(id: number, client: ApiClient = apiClient) {
  return required(
    unwrap(await client.GET('/api/admin/problems/{id}', { params: { path: { id } } })),
  );
}

export async function saveAdminProblem(
  id: number | undefined,
  body: ProblemWrite,
  client: ApiClient = apiClient,
) {
  const result =
    id === undefined
      ? await client.POST('/api/admin/problems', { body })
      : await client.PUT('/api/admin/problems/{id}', { params: { path: { id } }, body });
  return required(unwrap(result));
}

export async function compileChecker(
  mode: string,
  body: Schemas['CompileCheckerRequest'],
  client: ApiClient = apiClient,
) {
  const endpoint =
    mode === 'spj' ? '/api/admin/problems/compile-spj' : '/api/admin/problems/compile-interactive';
  return required(unwrap(await client.POST(endpoint, { body })));
}

export async function uploadProblemImage(file: File, client: ApiClient = apiClient) {
  return required(
    unwrap(
      await client.POST('/api/admin/uploads/problem', {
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

export async function listAdminTags(keyword?: string, client: ApiClient = apiClient) {
  return required(unwrap(await client.GET('/api/admin/tags', { params: { query: { keyword } } })));
}

export async function saveAdminTag(
  id: number | undefined,
  body: TagWrite,
  client: ApiClient = apiClient,
) {
  const result =
    id === undefined
      ? await client.POST('/api/admin/tags', { body })
      : await client.PUT('/api/admin/tags/{id}', { params: { path: { id } }, body });
  return required(unwrap(result));
}

export async function deleteAdminTag(id: number, client: ApiClient = apiClient) {
  unwrap(await client.DELETE('/api/admin/tags/{id}', { params: { path: { id } } }));
}

export async function listTestcases(id: number, client: ApiClient = apiClient) {
  return required(
    unwrap(await client.GET('/api/admin/problems/{id}/testcases', { params: { path: { id } } })),
  );
}

export async function reorderTestcases(
  id: number,
  body: Schemas['TestcaseReorderRequest'],
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.PUT('/api/admin/problems/{id}/testcases/reorder', {
        params: { path: { id } },
        body,
      }),
    ),
  );
}

export async function getTestcase(id: number, case_id: number, client: ApiClient = apiClient) {
  return required(
    unwrap(
      await client.GET('/api/admin/problems/{id}/testcases/{case_id}', {
        params: { path: { id, case_id } },
      }),
    ),
  );
}

export async function createTestcase(
  id: number,
  body: TestcaseWrite,
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.POST('/api/admin/problems/{id}/testcases', {
        params: { path: { id } },
        body,
      }),
    ),
  );
}

export async function updateTestcase(
  id: number,
  case_id: number,
  body: TestcaseUpdate,
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.PUT('/api/admin/problems/{id}/testcases/{case_id}', {
        params: { path: { id, case_id } },
        body,
      }),
    ),
  );
}

export async function deleteTestcase(id: number, case_id: number, client: ApiClient = apiClient) {
  unwrap(
    await client.DELETE('/api/admin/problems/{id}/testcases/{case_id}', {
      params: { path: { id, case_id } },
    }),
  );
}

export async function uploadTestcaseZip(
  id: number,
  mode: 'append' | 'replace',
  file: File,
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.POST('/api/admin/problems/{id}/testcases/upload', {
        params: { path: { id }, query: { mode } },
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

export async function replaceTestcaseFiles(
  id: number,
  case_id: number,
  input: File | null,
  output: File | null,
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.PUT('/api/admin/problems/{id}/testcases/{case_id}/files', {
        params: { path: { id, case_id } },
        body: { input_file: input?.name, output_file: output?.name },
        bodySerializer: () => {
          const form = new FormData();
          if (input) form.append('input_file', input);
          if (output) form.append('output_file', output);
          return form;
        },
      }),
    ),
  );
}

export async function downloadTestcase(
  id: number,
  case_id: number,
  side: 'in' | 'out',
  client: ApiClient = apiClient,
) {
  const result = await client.GET('/api/admin/problems/{id}/testcases/{case_id}/download', {
    params: { path: { id, case_id }, query: { side } },
    parseAs: 'blob',
  });
  if (result.data) return result.data;
  unwrap(result);
  throw new Error('Missing testcase download');
}

export async function exportTestcases(id: number, client: ApiClient = apiClient) {
  const result = await client.GET('/api/admin/problems/{id}/testcases/export', {
    params: { path: { id } },
    parseAs: 'blob',
  });
  if (result.data) return result.data;
  unwrap(result);
  throw new Error('Missing testcase archive');
}

export async function searchRejudgeContests(
  keyword?: string,
  all = false,
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.GET('/api/admin/contests', {
        params: { query: { page: 1, page_size: 50, keyword, scope: all ? 'all' : 'mine' } },
      }),
    ),
  );
}

export async function getRejudgeContest(id: number, client: ApiClient = apiClient) {
  return required(
    unwrap(await client.GET('/api/admin/contests/{id}', { params: { path: { id } } })),
  );
}

export async function requestRejudge(body: RejudgeScope, client: ApiClient = apiClient) {
  return required(unwrap(await client.POST('/api/admin/rejudge', { body })));
}
