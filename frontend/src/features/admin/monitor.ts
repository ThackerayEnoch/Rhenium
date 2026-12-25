import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, onMounted, onScopeDispose, ref, watch } from 'vue';
import { ApiError, isAuthHandled } from '@/api/errors';
import { useAdminActor, useAdminError } from './requests';
import {
  getMonitorError,
  getMonitorOverview,
  getSystemHealth,
  listMonitorErrors,
  listOperationLogs,
  listStuckSubmissions,
  resolveMonitorError,
} from './monitorApi';
import { useMonitorResource } from './monitorResource';

function localCalendar() {
  const date = new Date();
  const offset = -date.getTimezoneOffset() || 0;
  const day = [date.getFullYear(), date.getMonth() + 1, date.getDate()]
    .map((part) => String(part).padStart(2, '0'))
    .join('-');
  return { offset, day };
}

export function useAdminDashboard() {
  const client = useApiClient();
  const actor = useAdminActor();
  const adminError = useAdminError();
  const notify = useNotify();
  const now = ref(Date.now());
  const calendar = ref(localCalendar());
  const permitted = computed(() => actor.permits('monitor:view'));
  const canManage = computed(() => actor.permits('monitor:manage'));
  const deniedByServer = ref(false);
  const denied = computed(() => deniedByServer.value || !permitted.value);
  const diagnostic = ref<'stuck' | number>();
  const resolvingErrorIds = ref<Record<number, boolean>>({});
  const resolvingTokens = new Map<number, number>();
  let mounted = false;
  let sessionGen = 0;
  let manageGen = 0;
  let writeToken = 0;
  let interval: number | undefined;

  function reportError(reason: unknown) {
    if (isAuthHandled(reason)) return '';
    if (reason instanceof ApiError && (reason.status === 401 || reason.status === 403)) {
      deniedByServer.value = true;
      clear();
    }
    const message = adminError(reason);
    notify.error(message);
    return message;
  }

  const overview = useMonitorResource(
    async () => {
      const window = calendar.value;
      const data = await getMonitorOverview(window.offset, client);
      updateCalendar();
      return { ...data, calendar: window };
    },
    reportError,
    now,
    true,
  );
  const system = useMonitorResource(() => getSystemHealth(client), reportError, now, true);
  const errors = useMonitorResource(
    () => listMonitorErrors({ size: 50 }, client),
    reportError,
    now,
  );
  const operations = useMonitorResource(
    () => listOperationLogs({ size: 50 }, client),
    reportError,
    now,
  );
  const stuck = useMonitorResource(() => listStuckSubmissions(client), reportError, now);
  const errorDetail = useMonitorResource(
    () => {
      if (typeof diagnostic.value !== 'number') throw new Error('No selected error');
      return getMonitorError(diagnostic.value, client);
    },
    reportError,
    now,
  );

  const isToday = computed(() => overview.data.value?.calendar === calendar.value);

  function updateCalendar() {
    now.value = Date.now();
    const next = localCalendar();
    if (next.offset !== calendar.value.offset || next.day !== calendar.value.day) {
      calendar.value = next;
      overview.reset(true);
      if (mounted && !denied.value && !document.hidden) void overview.load();
    }
  }

  function refreshOverview() {
    if (denied.value) return;
    updateCalendar();
    return overview.load();
  }

  function refresh() {
    if (denied.value) return;
    return Promise.all([refreshOverview(), system.load(), errors.load(), operations.load()]);
  }

  function poll() {
    if (document.hidden || denied.value) return;
    updateCalendar();
    if (overview.due()) void overview.load();
    if (system.due()) void system.load();
  }

  function closeDiagnostic() {
    diagnostic.value = undefined;
    stuck.reset();
    errorDetail.reset();
  }

  function openDiagnostic(target: 'stuck' | number) {
    if (denied.value || diagnostic.value === target) return;
    closeDiagnostic();
    diagnostic.value = target;
    void (target === 'stuck' ? stuck.load() : errorDetail.load());
  }

  function invalidateManageWrites() {
    manageGen += 1;
    resolvingTokens.clear();
    resolvingErrorIds.value = {};
  }

  function clear() {
    sessionGen += 1;
    invalidateManageWrites();
    overview.reset();
    system.reset();
    errors.reset();
    operations.reset();
    closeDiagnostic();
  }

  async function setErrorResolved(id: number, isResolved: boolean) {
    if (denied.value || !canManage.value || resolvingErrorIds.value[id]) return;
    const opSession = sessionGen;
    const opManage = manageGen;
    const token = ++writeToken;
    resolvingTokens.set(id, token);
    resolvingErrorIds.value = { ...resolvingErrorIds.value, [id]: true };
    const isCurrentWrite = () =>
      opSession === sessionGen &&
      opManage === manageGen &&
      resolvingTokens.get(id) === token &&
      !denied.value &&
      canManage.value &&
      mounted;
    try {
      await resolveMonitorError(id, isResolved, client);
      if (!isCurrentWrite()) return;
      const currentErrors = errors.data.value;
      if (currentErrors) {
        errors.replace({
          ...currentErrors,
          items: currentErrors.items.map((item) =>
            item.id === id ? { ...item, is_resolved: isResolved } : item,
          ),
        });
      }
      if (diagnostic.value === id && errorDetail.data.value?.id === id) {
        errorDetail.replace({ ...errorDetail.data.value, is_resolved: isResolved });
      }
      notify.success(isResolved ? '已标记为已解决' : '已重新打开');
      updateCalendar();
      const refreshes: Promise<unknown>[] = [
        overview.reload(),
        errors.reload(),
        operations.reload(),
      ];
      if (diagnostic.value === id) refreshes.push(errorDetail.reload());
      void Promise.all(refreshes);
    } catch (reason) {
      if (!isCurrentWrite()) return;
      reportError(reason);
    } finally {
      if (resolvingTokens.get(id) === token) {
        resolvingTokens.delete(id);
        const { [id]: _done, ...rest } = resolvingErrorIds.value;
        resolvingErrorIds.value = rest;
      }
    }
  }

  watch(
    canManage,
    () => {
      invalidateManageWrites();
    },
    { flush: 'sync' },
  );

  watch(
    [() => actor.user.value?.id, permitted],
    () => {
      clear();
      deniedByServer.value = false;
      if (mounted) void refresh();
    },
    { flush: 'sync' },
  );

  onMounted(() => {
    mounted = true;
    void refresh();
    interval = window.setInterval(poll, 1000);
    document.addEventListener('visibilitychange', poll);
    window.addEventListener('focus', poll);
  });

  onScopeDispose(() => {
    mounted = false;
    window.clearInterval(interval);
    document.removeEventListener('visibilitychange', poll);
    window.removeEventListener('focus', poll);
    clear();
  });

  return {
    calendar,
    isToday,
    denied,
    permitted,
    canManage,
    resolvingErrorIds,
    setErrorResolved,
    overview,
    system,
    errors,
    operations,
    diagnostic,
    stuck,
    errorDetail,
    openDiagnostic,
    closeDiagnostic,
    refresh,
    refreshOverview,
  };
}
