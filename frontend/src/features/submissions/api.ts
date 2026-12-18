import { apiClient } from '@/api/client';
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

export async function listLanguages(): Promise<Language[]> {
  return requireData(unwrap<Language[]>(await apiClient.GET('/api/languages')));
}

export async function listSubmissions(query: SubmissionQuery): Promise<SubmissionPage> {
  return requireData(
    unwrap<SubmissionPage>(await apiClient.GET('/api/submissions', { params: { query } })),
  );
}

export async function getSubmission(id: number): Promise<SubmissionDetail> {
  return requireData(
    unwrap<SubmissionDetail>(
      await apiClient.GET('/api/submissions/{id}', { params: { path: { id } } }),
    ),
  );
}

export async function getSubmissionStatus(id: number): Promise<SubmissionStatus> {
  return requireData(
    unwrap<SubmissionStatus>(
      await apiClient.GET('/api/submissions/{id}/status', { params: { path: { id } } }),
    ),
  );
}

export async function submitCode(body: SubmitRequest): Promise<SubmitResponse> {
  return requireData(unwrap<SubmitResponse>(await apiClient.POST('/api/submissions', { body })));
}
