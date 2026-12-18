import { apiClient } from '@/api/client';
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

export async function listAdminNotices(page: number, pageSize: number) {
  return required(
    unwrap(
      await apiClient.GET('/api/admin/notices', {
        params: { query: { page, page_size: pageSize } },
      }),
    ),
  );
}

export async function createAdminNotice(body: NoticeCreate) {
  return required(unwrap(await apiClient.POST('/api/admin/notices', { body })));
}

export async function updateAdminNotice(id: number, body: NoticeUpdate) {
  return required(
    unwrap(
      await apiClient.PUT('/api/admin/notices/{id}', {
        params: { path: { id } },
        body,
      }),
    ),
  );
}

export async function deleteAdminNotice(id: number) {
  unwrap(await apiClient.DELETE('/api/admin/notices/{id}', { params: { path: { id } } }));
}
