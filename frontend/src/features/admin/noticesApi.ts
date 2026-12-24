import { apiClient, type ApiClient } from '@/api/client';
import { unwrap } from '@/api/errors';
import type { components } from '@/api/generated/schema';

type Schemas = components['schemas'];
export type Notice = Schemas['NoticeDto'];
export type NoticeCreate = Schemas['CreateNoticeRequest'];
export type NoticeUpdate = Schemas['UpdateNoticeRequest'];

function required<T>(data: T | null | undefined): T {
  if (data == null) throw new Error('API response did not include data');
  return data;
}

export async function listAdminNotices(
  page: number,
  pageSize: number,
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.GET('/api/admin/notices', {
        params: { query: { page, page_size: pageSize } },
      }),
    ),
  );
}

export async function createAdminNotice(body: NoticeCreate, client: ApiClient = apiClient) {
  return required(unwrap(await client.POST('/api/admin/notices', { body })));
}

export async function updateAdminNotice(
  id: number,
  body: NoticeUpdate,
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.PUT('/api/admin/notices/{id}', {
        params: { path: { id } },
        body,
      }),
    ),
  );
}

export async function deleteAdminNotice(id: number, client: ApiClient = apiClient) {
  unwrap(await client.DELETE('/api/admin/notices/{id}', { params: { path: { id } } }));
}
