import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, ref, watch } from 'vue';
import { getLoginLogStats, kickUser, listLoginLogs, listOnlineUsers } from './api';
import { useAdminAction, useAdminActor, useAdminQuery } from './requests';

export function useOnlineUsers() {
  const client = useApiClient();
  const notify = useNotify();
  const { user, permits } = useAdminActor();
  const page = ref(1);
  const pageSize = ref(10);
  const query = useAdminQuery(() => listOnlineUsers(page.value, pageSize.value, client));
  const action = useAdminAction();
  const canView = computed(() => permits('online:view'));
  watch(
    [user, canView],
    () => {
      query.clear();
      action.clear();
    },
    { flush: 'sync' },
  );
  watch(
    [page, pageSize, user, canView],
    () => {
      if (canView.value) void query.load();
    },
    { immediate: true },
  );

  async function disconnect(id: number) {
    if (!permits('online:delete')) return;
    if (await action.run(() => kickUser(id, client))) {
      notify.success('已断开用户会话。');
      if (page.value > 1 && query.data.value?.items.length === 1) page.value -= 1;
      else void query.load();
    }
  }

  return { permits, page, pageSize, query, action, disconnect, canView };
}

export function useLoginLogs() {
  const client = useApiClient();
  const pageSize = ref(10);
  const searchContent = ref('');
  const search = ref('');
  const statusFilter = ref<'all' | 'success' | 'failure'>('all');
  const cursor = ref<number>();
  const trail = ref<(number | undefined)[]>([]);

  const stats = useAdminQuery(() => getLoginLogStats(client));
  const query = useAdminQuery(() => {
    const value = search.value;
    const isIp = value.includes(':') || /^\d+(?:\.\d+){3}$/.test(value);
    return listLoginLogs(
      {
        size: pageSize.value,
        cursor: cursor.value,
        username: !isIp && value ? value : undefined,
        ip: isIp ? value : undefined,
        is_success: statusFilter.value === 'all' ? undefined : statusFilter.value === 'success',
      },
      client,
    );
  });
  const next = computed(() =>
    query.data.value?.has_more ? query.data.value.next_cursor : undefined,
  );

  function firstPage() {
    cursor.value = undefined;
    trail.value = [];
  }

  function refresh() {
    search.value = searchContent.value.trim();
    firstPage();
    void query.load();
    void stats.load();
  }

  function goNext() {
    if (next.value == null || query.loading.value) return;
    trail.value.push(cursor.value);
    cursor.value = next.value;
    void query.load();
  }

  function goPrevious() {
    if (!trail.value.length || query.loading.value) return;
    cursor.value = trail.value.pop();
    void query.load();
  }

  watch([statusFilter, pageSize], refresh, { immediate: true });

  return {
    pageSize,
    searchContent,
    statusFilter,
    query,
    stats,
    refresh,
    goNext,
    goPrevious,
    next,
    trail,
  };
}

export function exportLoginLogs(
  rows: NonNullable<Awaited<ReturnType<typeof listLoginLogs>>>['items'],
) {
  if (!rows.length) return;
  const table = [
    ['ID', '用户', '登录IP', '状态', '详情/原因', '客户端', '登录时间'],
    ...rows.map(({ id, username, ip, is_success, failure_reason, user_agent, created_at }) => [
      String(id),
      username,
      ip,
      is_success ? '成功' : '失败',
      failure_reason ?? '',
      user_agent ?? '',
      created_at,
    ]),
  ];
  const content = table
    .map((row) =>
      row
        .map((text) => {
          const safe = /^\s*[=+\-@\t\r\n]/.test(text) ? "'" + text : text;
          return '"' + safe.replaceAll('"', '""') + '"';
        })
        .join(','),
    )
    .join('\r\n');
  const url = URL.createObjectURL(
    new Blob(['\uFEFF', content], { type: 'text/csv;charset=utf-8' }),
  );
  const link = document.createElement('a');
  link.href = url;
  link.download = '登录日志.csv';
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 0);
}
