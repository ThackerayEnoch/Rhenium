import { apiClient, type ApiClient } from '@/api/client';
import { unwrap } from '@/api/errors';
import type { components } from '@/api/generated/schema';
import { safeSiteImage } from '@/features/site/presentation';
import type { SettingsKey } from './groups';
import type { SettingsValue } from './values';

type Schemas = components['schemas'];
export type ConfigRow = Schemas['SystemConfigDto'];
type WriteRequest = Schemas['UpdateSystemConfigRequest'];

function required<T>(value: T | null | undefined): T {
  if (value == null) throw new Error('配置响应缺少数据');
  return value;
}

export async function listSettings(client: ApiClient = apiClient) {
  return required(unwrap(await client.GET('/api/admin/system-configs', { cache: 'no-store' })));
}

export async function saveSetting(
  key: SettingsKey,
  value: SettingsValue,
  revision: string,
  client: ApiClient = apiClient,
) {
  const body: WriteRequest = {
    // Utoipa's open JSON object is generated as Record<string, never>.
    // The group editor receives and validates only the exported managed value schemas.
    value: value as unknown as WriteRequest['value'],
    expected_revision: revision,
  };
  const result = required(
    unwrap(
      await client.PUT('/api/admin/system-configs/{key}', { params: { path: { key } }, body }),
    ),
  );
  if (result.key !== key) throw new Error('配置保存响应与请求键不匹配');
  return 'revision' in result
    ? { kind: 'row' as const, row: result }
    : { kind: 'receipt' as const, key: result.key };
}

export async function uploadBanner(file: File, client: ApiClient = apiClient) {
  const result = required(
    unwrap(
      await client.POST('/api/admin/uploads/site', {
        body: { file: file.name },
        bodySerializer: () => {
          const form = new FormData();
          form.append('file', file, file.name);
          return form;
        },
      }),
    ),
  );
  const url = safeSiteImage(result.url);
  if (!url?.startsWith('/api/uploads/site/')) throw new Error('上传响应没有可用的站点图片地址');
  return url;
}
