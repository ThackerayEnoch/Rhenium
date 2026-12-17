import type { components } from '@/api/generated/schema';
import { apiClient } from '@/api/client';
import { unwrap } from '@/api/errors';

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

export async function listNotices(page: number, pageSize: number): Promise<NoticePage> {
  return requireData(
    unwrap<NoticePage>(
      await apiClient.GET('/api/notices', { params: { query: { page, page_size: pageSize } } }),
    ),
  );
}

export async function getNotice(id: number): Promise<Notice> {
  return requireData(
    unwrap<Notice>(await apiClient.GET('/api/notices/{id}', { params: { path: { id } } })),
  );
}

export async function getPublicProfile(id: number): Promise<PublicProfile> {
  return requireData(
    unwrap<PublicProfile>(await apiClient.GET('/api/users/{id}', { params: { path: { id } } })),
  );
}

export async function getCurrentProfile(): Promise<CurrentUser> {
  return requireData(unwrap<CurrentUser>(await apiClient.GET('/api/users/me')));
}

export async function updateCurrentProfile(body: ProfileUpdate): Promise<void> {
  unwrap(await apiClient.PUT('/api/users/me', { body }));
}

export async function uploadAvatar(file: File): Promise<components['schemas']['UploadMediaDto']> {
  const body: components['schemas']['ImageUploadForm'] = { file: file.name };
  return requireData(
    unwrap<components['schemas']['UploadMediaDto']>(
      await apiClient.POST('/api/users/me/avatar', {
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

export async function getRanking(page: number, pageSize: number): Promise<RankingPage> {
  return requireData(
    unwrap<RankingPage>(
      await apiClient.GET('/api/users/rank', { params: { query: { page, page_size: pageSize } } }),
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
  return value;
}
