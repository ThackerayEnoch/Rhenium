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
  const deniedByServer = ref(false);
  const denied = computed(() => deniedByServer.value || !permitted.value);
  const diagnostic = ref<'stuck' | number>();
  let mounted = false;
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

  function clear() {
    overview.reset();
    system.reset();
    errors.reset();
    operations.reset();
    closeDiagnostic();
  }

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
