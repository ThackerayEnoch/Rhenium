import { apiClient } from '@/api/client';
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

export async function listIssues(query: IssueQuery) {
  return required(unwrap(await apiClient.GET('/api/issues', { params: { query } })));
}

export async function getIssue(id: number) {
  return required(unwrap(await apiClient.GET('/api/issues/{id}', { params: { path: { id } } })));
}

export async function createIssue(body: CreateIssue) {
  return required(unwrap(await apiClient.POST('/api/issues', { body })));
}

export async function updateIssue(id: number, body: IssueUpdate) {
  return required(
    unwrap(await apiClient.PUT('/api/issues/{id}', { params: { path: { id } }, body })),
  );
}

export async function commentOnIssue(id: number, content: string) {
  return required(
    unwrap(
      await apiClient.POST('/api/issues/{id}/comments', {
        params: { path: { id } },
        body: { content },
      }),
    ),
  );
}

export async function deleteIssue(id: number) {
  unwrap(await apiClient.DELETE('/api/admin/issues/{id}', { params: { path: { id } } }));
}

export async function deleteIssueComment(id: number, commentId: number) {
  unwrap(
    await apiClient.DELETE('/api/admin/issues/{id}/comments/{comment_id}', {
      params: { path: { id, comment_id: commentId } },
    }),
  );
}

export async function uploadIssueImage(file: File) {
  const body: Schemas['ImageUploadForm'] = { file: file.name };
  return required(
    unwrap(
      await apiClient.POST('/api/uploads/issue', {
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
