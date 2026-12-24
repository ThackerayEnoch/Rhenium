import { apiClient, type ApiClient } from '@/api/client';
import { unwrap } from '@/api/errors';
import type { components, operations } from '@/api/generated/schema';

type Schemas = components['schemas'];

export type Language = Schemas['LanguageDto'];
export type JudgeStatus = Schemas['JudgeStatus'];
export type SubmitRequest = Schemas['SubmitRequest'];
export type SubmitResponse = Schemas['SubmitResponse'];
export type Submission = Schemas['SubmissionListItemDto'];
export type SubmissionDetail = Schemas['SubmissionDetailDto'];
export type SubmissionStatus = Schemas['SubmissionStatusDto'];
export type SubmissionPage = Schemas['CursorPageData_SubmissionListItemDto'];
export type SubmissionQuery = NonNullable<operations['list_submissions']['parameters']['query']>;

function requireData<T>(data: T | null | undefined): T {
  if (data == null) throw new Error('API response did not include data');
  return data;
}

export async function listLanguages(client: ApiClient = apiClient): Promise<Language[]> {
  return requireData(unwrap<Language[]>(await client.GET('/api/languages')));
}

export async function listSubmissions(
  query: SubmissionQuery,
  client: ApiClient = apiClient,
): Promise<SubmissionPage> {
  return requireData(
    unwrap<SubmissionPage>(await client.GET('/api/submissions', { params: { query } })),
  );
}

export async function getSubmission(
  id: number,
  client: ApiClient = apiClient,
): Promise<SubmissionDetail> {
  return requireData(
    unwrap<SubmissionDetail>(
      await client.GET('/api/submissions/{id}', { params: { path: { id } } }),
    ),
  );
}

export async function getSubmissionStatus(
  id: number,
  client: ApiClient = apiClient,
): Promise<SubmissionStatus> {
  return requireData(
    unwrap<SubmissionStatus>(
      await client.GET('/api/submissions/{id}/status', { params: { path: { id } } }),
    ),
  );
}

export async function submitCode(
  body: SubmitRequest,
  client: ApiClient = apiClient,
): Promise<SubmitResponse> {
  return requireData(unwrap<SubmitResponse>(await client.POST('/api/submissions', { body })));
}
