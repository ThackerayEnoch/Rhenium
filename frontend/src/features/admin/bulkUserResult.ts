import { computed, ref, shallowRef } from 'vue';
import { apiClient, type ApiClient } from '@/api/client';
import { unwrap, isAuthHandled } from '@/api/errors';
import type { AuthUser } from '@/features/auth/session';
import { hasAdminPermission } from './access';
import type { AdminUser, importUsers } from './api';

type ImportResponse = Awaited<ReturnType<typeof importUsers>>;
type Account = Pick<AdminUser, 'id' | 'username' | 'nickname'> & {
  expire_at: string | null;
  need_change_password: boolean;
};

export const randomResultLifetime = 5 * 60 * 1000;

export function bulkResultAccounts(
  usernames: readonly string[],
  response: ImportResponse,
): Account[] | null {
  if (
    !usernames.length ||
    response.created_count !== usernames.length ||
    !Array.isArray(response.items) ||
    response.items.length !== usernames.length
  )
    return null;
  const expected = new Set(usernames);
  const ids = new Set<number>();
  const accounts = new Map<string, Account>();
  for (const row of response.items) {
    const user = row?.user;
    if (
      !user ||
      !expected.has(user.username) ||
      accounts.has(user.username) ||
      !Number.isSafeInteger(user.id) ||
      user.id <= 0 ||
      ids.has(user.id) ||
      typeof user.nickname !== 'string' ||
      typeof user.password_initialized !== 'boolean' ||
      (user.expire_at != null &&
        (typeof user.expire_at !== 'string' || !Number.isFinite(Date.parse(user.expire_at))))
    )
      return null;
    ids.add(user.id);
    accounts.set(user.username, {
      id: user.id,
      username: user.username,
      nickname: user.nickname,
      expire_at: user.expire_at ?? null,
      need_change_password: !user.password_initialized,
    });
  }
  return usernames.flatMap((name) => accounts.get(name) ?? []);
}

export function excelAccountText(value: string) {
  return /^(?:\s*[=+@-]|[\t\r\n])/.test(value) ? `'${value}` : value;
}

function downloadExcel(bytes: ArrayBuffer, name: string) {
  const url = URL.createObjectURL(
    new Blob([bytes], {
      type: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    }),
  );
  const link = document.createElement('a');
  link.href = url;
  link.download = name;
  try {
    document.body.append(link);
    link.click();
  } finally {
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 0);
  }
}

export function useBulkUserResult(
  currentActor: () => AuthUser | null,
  client: ApiClient = apiClient,
) {
  const accounts = shallowRef<Account[]>();
  const randomAvailable = ref(false);
  const busy = ref(false);
  const message = ref('');
  const error = ref('');
  const random = new Map<string, string>();
  let actor: AuthUser | null = null;
  let revision = 0;
  let expiresAt = 0;
  let elapsedDeadline = 0;
  let expiryTimer: ReturnType<typeof setTimeout> | undefined;

  function discardRandom() {
    random.clear();
    randomAvailable.value = false;
    if (expiryTimer !== undefined) clearTimeout(expiryTimer);
    expiryTimer = undefined;
  }

  function clear() {
    revision += 1;
    actor = null;
    accounts.value = undefined;
    message.value = '';
    error.value = '';
    discardRandom();
  }

  function complete(names: readonly string[], response: ImportResponse) {
    const confirmed = bulkResultAccounts(names, response);
    actor = currentActor();
    if (!confirmed || !hasAdminPermission(actor, 'user:create')) {
      clear();
      return false;
    }
    accounts.value = confirmed;
    if (random.size === names.length && names.every((name) => random.has(name))) {
      expiresAt = Date.now() + randomResultLifetime;
      elapsedDeadline = performance.now() + randomResultLifetime;
      randomAvailable.value = true;
      expiryTimer = setTimeout(discardRandom, randomResultLifetime);
    } else {
      discardRandom();
    }
    return true;
  }

  function valid(attempt: number, sensitive: boolean) {
    if (attempt !== revision || !accounts.value) return false;
    if (currentActor() !== actor || !hasAdminPermission(actor, 'user:create')) {
      clear();
      error.value = '当前会话没有权限交付此批次。';
      return false;
    }
    if (sensitive && (Date.now() >= expiresAt || performance.now() >= elapsedDeadline)) {
      discardRandom();
      error.value = '随机初始值已过期。';
    }
    return !sensitive || randomAvailable.value;
  }

  async function deliver(kind: 'json' | 'excel' | 'random') {
    const attempt = revision;
    const sensitive = kind === 'random';
    if (busy.value || !valid(attempt, sensitive)) return;
    busy.value = true;
    error.value = '';
    message.value = '';
    try {
      const xlsx = kind === 'json' ? undefined : await import('xlsx');
      if (!valid(attempt, sensitive)) return;
      const account = unwrap(await client.GET('/api/users/me', { cache: 'no-store' }));
      if (!valid(attempt, sensitive)) return;
      if (!account || account.id !== actor?.id || !hasAdminPermission(account, 'user:create')) {
        clear();
        error.value = '当前会话没有权限交付此批次。';
        return;
      }
      const confirmed = accounts.value;
      if (!confirmed) return;
      if (!xlsx) {
        await navigator.clipboard.writeText(JSON.stringify(confirmed, null, 2));
        if (valid(attempt, false)) message.value = '已复制账号 JSON。';
        return;
      }
      const rows: string[][] = [];
      if (sensitive) {
        rows.push(['用户名', '随机初始值']);
        for (const { username } of confirmed) {
          const value = random.get(username);
          if (!value) {
            discardRandom();
            error.value = '无法核对本批随机初始值。';
            return;
          }
          rows.push([username, value]);
        }
      } else {
        rows.push(
          ['用户 ID', '用户名', '昵称', '到期时间', '首次改密'],
          ...confirmed.map((row) => [
            String(row.id),
            row.username,
            excelAccountText(row.nickname),
            row.expire_at ?? '',
            row.need_change_password ? '需要' : '无需',
          ]),
        );
      }
      const workbook = xlsx.utils.book_new();
      xlsx.utils.book_append_sheet(workbook, xlsx.utils.aoa_to_sheet(rows), '账号');
      const bytes: ArrayBuffer = xlsx.write(workbook, { bookType: 'xlsx', type: 'array' });
      if (!valid(attempt, sensitive)) return;
      downloadExcel(bytes, sensitive ? '本批随机初始值.xlsx' : '本批账号.xlsx');
      if (sensitive) discardRandom();
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      if (attempt === revision) {
        clear();
        error.value = '未能确认当前授权或完成交付。请核对本批账号。';
      }
    } finally {
      busy.value = false;
    }
  }

  return {
    accounts: computed(() => accounts.value),
    randomAvailable: computed(() => randomAvailable.value),
    busy: computed(() => busy.value),
    message,
    error,
    rememberRandom: (username: string, password: string) => random.set(username, password),
    discardRandom,
    complete,
    clear,
    deliver,
  };
}
