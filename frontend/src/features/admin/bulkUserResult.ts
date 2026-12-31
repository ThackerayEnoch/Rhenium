import { computed, ref, shallowRef } from 'vue';
import { apiClient, type ApiClient } from '@/api/client';
import { unwrap, isAuthHandled } from '@/api/errors';
import type { AuthUser } from '@/features/auth/session';
import { hasAdminPermission } from './access';
import type { AdminUser, importUsers } from './api';

type ImportResponse = Awaited<ReturnType<typeof importUsers>>;
export type ConfirmedAccount = Pick<AdminUser, 'id' | 'username' | 'nickname'> & {
  expire_at: string | null;
  need_change_password: boolean;
};

export const randomResultLifetime = 5 * 60 * 1000;

export function bulkResultAccounts(
  usernames: readonly string[],
  response: ImportResponse,
): ConfirmedAccount[] | null {
  if (
    !usernames.length ||
    response.created_count !== usernames.length ||
    !Array.isArray(response.items) ||
    response.items.length !== usernames.length
  )
    return null;
  const expected = new Set(usernames);
  const ids = new Set<number>();
  const accounts = new Map<string, ConfirmedAccount>();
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

export function downloadExcel(bytes: ArrayBuffer, name: string) {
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

export interface BulkUserResultHooks {
  onSensitiveCleared?: () => void;
  onAuthInvalidated?: () => void;
}

export function useBulkUserResult(
  currentActor: () => AuthUser | null,
  client: ApiClient = apiClient,
  hooks?: BulkUserResultHooks,
) {
  const accounts = shallowRef<ConfirmedAccount[]>();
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
  let runRandomMode = false;
  let confirmedIds = new Set<number>();
  let confirmedNames = new Set<string>();

  function discardRandom(notifyHook = true) {
    const hadRandom = random.size > 0 || randomAvailable.value;
    random.clear();
    randomAvailable.value = false;
    runRandomMode = false;
    expiresAt = 0;
    elapsedDeadline = 0;
    if (expiryTimer !== undefined) clearTimeout(expiryTimer);
    expiryTimer = undefined;
    if (notifyHook && hadRandom) hooks?.onSensitiveCleared?.();
  }

  function clear() {
    revision += 1;
    actor = null;
    accounts.value = undefined;
    confirmedIds = new Set();
    confirmedNames = new Set();
    message.value = '';
    error.value = '';
    discardRandom(false);
  }

  function dismiss() {
    const hadResult = Boolean(accounts.value?.length || randomAvailable.value || random.size > 0);
    clear();
    if (hadResult) hooks?.onSensitiveCleared?.();
  }

  function failAuthInvalidation(errText: string) {
    clear();
    hooks?.onAuthInvalidated?.();
    error.value = errText;
  }

  function invalidateOnDraftChange() {
    if (!accounts.value?.length && !randomAvailable.value && !busy.value) return;
    revision += 1;
    actor = null;
    accounts.value = undefined;
    confirmedIds = new Set();
    confirmedNames = new Set();
    message.value = '';
    error.value = '';
    discardRandom(false);
  }

  function startRandomExpiryTimer() {
    if (expiryTimer !== undefined) clearTimeout(expiryTimer);
    expiresAt = Date.now() + randomResultLifetime;
    elapsedDeadline = performance.now() + randomResultLifetime;
    randomAvailable.value = true;
    expiryTimer = setTimeout(discardRandom, randomResultLifetime);
  }

  function beginRun(actorSnapshot: AuthUser | null, isRandomMode: boolean) {
    clear();
    if (!hasAdminPermission(actorSnapshot, 'user:create')) return false;
    actor = actorSnapshot;
    runRandomMode = isRandomMode;
    return true;
  }

  function appendChunk(
    names: readonly string[],
    response: ImportResponse,
    chunkPasswords?: ReadonlyMap<string, string>,
  ): ConfirmedAccount[] | null {
    const confirmed = bulkResultAccounts(names, response);
    if (
      !confirmed ||
      !actor ||
      currentActor() !== actor ||
      !hasAdminPermission(actor, 'user:create')
    )
      return null;
    for (const item of confirmed) {
      if (confirmedIds.has(item.id) || confirmedNames.has(item.username)) return null;
    }
    for (const item of confirmed) {
      confirmedIds.add(item.id);
      confirmedNames.add(item.username);
    }
    accounts.value = [...(accounts.value ?? []), ...confirmed];
    if (runRandomMode) {
      if (chunkPasswords && confirmed.every((item) => chunkPasswords.has(item.username))) {
        for (const item of confirmed) {
          const password = chunkPasswords.get(item.username);
          if (password) random.set(item.username, password);
        }
      } else {
        discardRandom();
      }
    }
    return confirmed;
  }

  function finalizeRun() {
    const confirmed = accounts.value;
    if (
      !confirmed?.length ||
      !actor ||
      currentActor() !== actor ||
      !hasAdminPermission(actor, 'user:create')
    ) {
      clear();
      return;
    }
    if (
      runRandomMode &&
      random.size === confirmed.length &&
      confirmed.every((item) => random.has(item.username))
    ) {
      startRandomExpiryTimer();
    } else {
      discardRandom();
    }
  }

  function complete(names: readonly string[], response: ImportResponse) {
    const confirmed = bulkResultAccounts(names, response);
    actor = currentActor();
    if (!confirmed || !hasAdminPermission(actor, 'user:create')) {
      clear();
      return false;
    }
    confirmedIds = new Set(confirmed.map((item) => item.id));
    confirmedNames = new Set(confirmed.map((item) => item.username));
    accounts.value = confirmed;
    if (random.size === names.length && names.every((name) => random.has(name))) {
      runRandomMode = true;
      startRandomExpiryTimer();
    } else {
      discardRandom();
    }
    return true;
  }

  function valid(attempt: number, sensitive: boolean) {
    if (attempt !== revision || !accounts.value?.length) return false;
    if (currentActor() !== actor || !hasAdminPermission(actor, 'user:create')) {
      failAuthInvalidation('当前会话没有权限交付此批次。');
      return false;
    }
    if (sensitive && (Date.now() >= expiresAt || performance.now() >= elapsedDeadline)) {
      discardRandom(true);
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
        failAuthInvalidation('当前会话没有权限交付此批次。');
        return;
      }
      const confirmed = accounts.value;
      if (!confirmed?.length) return;
      if (!xlsx) {
        await navigator.clipboard.writeText(JSON.stringify(confirmed, null, 2));
        if (valid(attempt, false)) message.value = '已复制账号 JSON。';
        return;
      }
      const rows: string[][] = [];
      if (sensitive) {
        rows.push(['用户名', '昵称', '随机初始密码', '到期时间', '首次改密']);
        for (const item of confirmed) {
          const value = random.get(item.username);
          if (!value) {
            discardRandom();
            error.value = '无法核对本批随机初始值。';
            return;
          }
          rows.push([
            excelAccountText(item.username),
            excelAccountText(item.nickname),
            excelAccountText(value),
            item.expire_at ?? '',
            item.need_change_password ? '需要' : '无需',
          ]);
        }
      } else {
        rows.push(
          ['用户 ID', '用户名', '昵称', '到期时间', '首次改密'],
          ...confirmed.map((row) => [
            String(row.id),
            excelAccountText(row.username),
            excelAccountText(row.nickname),
            row.expire_at ?? '',
            row.need_change_password ? '需要' : '无需',
          ]),
        );
      }
      const workbook = xlsx.utils.book_new();
      xlsx.utils.book_append_sheet(workbook, xlsx.utils.aoa_to_sheet(rows), '已创建账号');
      const bytes: ArrayBuffer = xlsx.write(workbook, { bookType: 'xlsx', type: 'array' });
      if (!valid(attempt, sensitive)) return;
      downloadExcel(bytes, sensitive ? '已创建账号随机初始值.xlsx' : '已创建账号.xlsx');
      if (sensitive) discardRandom();
    } catch (reason) {
      if (isAuthHandled(reason)) {
        if (attempt === revision) hooks?.onAuthInvalidated?.();
        return;
      }
      if (attempt === revision) {
        failAuthInvalidation('未能确认当前授权或完成交付。请核对本批账号。');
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
    beginRun,
    appendChunk,
    finalizeRun,
    complete,
    clear,
    dismiss,
    invalidateOnDraftChange,
    deliver,
  };
}
