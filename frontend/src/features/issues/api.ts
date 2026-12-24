import { apiClient, type ApiClient } from '@/api/client';
import { ApiError, unwrap } from '@/api/errors';
import type { components, operations } from '@/api/generated/schema';

type Schemas = components['schemas'];
export type Issue = Schemas['IssueDto'];
export type IssueDetail = Schemas['IssueDetailDto'];
export type IssueComment = Schemas['IssueCommentDto'];
export type IssueQuery = NonNullable<operations['issue_list']['parameters']['query']>;
export type CreateIssue = Schemas['CreateIssueRequest'];
export type IssueUpdate = Schemas['UpdateIssueRequest'];

function required<T>(data: T | null | undefined): T {
  if (data == null) throw new Error('API response did not include data');
  return data;
}

export async function listIssues(query: IssueQuery, client: ApiClient = apiClient) {
  return required(unwrap(await client.GET('/api/issues', { params: { query } })));
}

export async function getIssue(id: number, client: ApiClient = apiClient) {
  return required(unwrap(await client.GET('/api/issues/{id}', { params: { path: { id } } })));
}

export async function createIssue(body: CreateIssue, client: ApiClient = apiClient) {
  return required(unwrap(await client.POST('/api/issues', { body })));
}

export async function updateIssue(id: number, body: IssueUpdate, client: ApiClient = apiClient) {
  return required(unwrap(await client.PUT('/api/issues/{id}', { params: { path: { id } }, body })));
}

export async function commentOnIssue(id: number, content: string, client: ApiClient = apiClient) {
  return required(
    unwrap(
      await client.POST('/api/issues/{id}/comments', {
        params: { path: { id } },
        body: { content },
      }),
    ),
  );
}

export async function deleteIssue(id: number, client: ApiClient = apiClient) {
  unwrap(await client.DELETE('/api/admin/issues/{id}', { params: { path: { id } } }));
}

export async function deleteIssueComment(
  id: number,
  commentId: number,
  client: ApiClient = apiClient,
) {
  unwrap(
    await client.DELETE('/api/admin/issues/{id}/comments/{comment_id}', {
      params: { path: { id, comment_id: commentId } },
    }),
  );
}

export async function uploadIssueImage(file: File, client: ApiClient = apiClient) {
  const body: Schemas['ImageUploadForm'] = { file: file.name };
  return required(
    unwrap(
      await client.POST('/api/uploads/issue', {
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

export function issueError(error: unknown, fallback: string): string {
  if (!(error instanceof ApiError)) return fallback;
  if (error.status >= 500) return error.message;
  if (error.serverMessage) return error.serverMessage;
  if (error.code === 'FEATURE_DISABLED') return '当前暂不允许提交或修改问题反馈。';
  if (error.status === 413) return '图片超过上传大小限制。';
  if (error.status === 404) return '反馈或评论不存在。';
  if (error.status === 400) return fallback;
  return error.message;
}
