import type { components } from '@/api/generated/schema';
import { apiClient, type ApiClient } from '@/api/client';
import { unwrap } from '@/api/errors';
import { withAppBase } from '@/shared/appBase';

export type Notice = components['schemas']['NoticeDto'];
export type NoticePage = NonNullable<
  components['schemas']['ApiResponse_PageData_NoticeDto']['data']
>;
export type PublicProfile = components['schemas']['PublicUserProfileDto'];
export type RankingPage = NonNullable<
  components['schemas']['ApiResponse_PageData_UserRankItemDto']['data']
>;
export type CurrentUser = components['schemas']['CurrentUserDto'];
export type ProfileUpdate = components['schemas']['UpdateMyProfileRequest'];

function requireData<T>(value: T | null | undefined): T {
  if (value == null) throw new Error('API response did not include data');
  return value;
}

export async function listNotices(
  page: number,
  pageSize: number,
  client: ApiClient = apiClient,
): Promise<NoticePage> {
  return requireData(
    unwrap<NoticePage>(
      await client.GET('/api/notices', { params: { query: { page, page_size: pageSize } } }),
    ),
  );
}

export async function getNotice(id: number, client: ApiClient = apiClient): Promise<Notice> {
  return requireData(
    unwrap<Notice>(await client.GET('/api/notices/{id}', { params: { path: { id } } })),
  );
}

export async function getPublicProfile(
  id: number,
  client: ApiClient = apiClient,
): Promise<PublicProfile> {
  return requireData(
    unwrap<PublicProfile>(await client.GET('/api/users/{id}', { params: { path: { id } } })),
  );
}

export async function getCurrentProfile(client: ApiClient = apiClient): Promise<CurrentUser> {
  return requireData(unwrap<CurrentUser>(await client.GET('/api/users/me')));
}

export async function updateCurrentProfile(
  body: ProfileUpdate,
  client: ApiClient = apiClient,
): Promise<void> {
  unwrap(await client.PUT('/api/users/me', { body }));
}

export async function uploadAvatar(
  file: File,
  client: ApiClient = apiClient,
): Promise<components['schemas']['UploadMediaDto']> {
  const body: components['schemas']['ImageUploadForm'] = { file: file.name };
  return requireData(
    unwrap<components['schemas']['UploadMediaDto']>(
      await client.POST('/api/users/me/avatar', {
        body,
        bodySerializer: () => {
          const formData = new FormData();
          formData.append('file', file, file.name);
          return formData;
        },
      }),
    ),
  );
}

export async function getRanking(
  page: number,
  pageSize: number,
  client: ApiClient = apiClient,
): Promise<RankingPage> {
  return requireData(
    unwrap<RankingPage>(
      await client.GET('/api/users/rank', { params: { query: { page, page_size: pageSize } } }),
    ),
  );
}

export function safeAvatarUrl(value: string | null | undefined): string | null {
  if (
    !value ||
    !/^\/api\/uploads\/avatar\/[A-Za-z0-9_-]+\.(?:jpe?g|png|gif|webp)$/i.test(value) ||
    value.includes('..')
  ) {
    return null;
  }
  return withAppBase(value);
}
