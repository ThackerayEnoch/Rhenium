import { computed, ref, shallowRef, type Ref } from 'vue';

export interface MonitorPanelState {
  loading: boolean;
  error: string;
  receivedAt: number | undefined;
  stale: boolean;
}

export const monitorRefreshMs = 30_000;

export function useMonitorResource<T>(
  query: () => Promise<T>,
  handleError: (error: unknown) => string,
  now: Ref<number>,
  ages = false,
) {
  const data = shallowRef<T>();
  const loading = ref(false);
  const error = ref('');
  const receivedAt = ref<number>();
  let requestedAt = -Infinity;
  let generation = 0;

  const stale = computed(
    () =>
      receivedAt.value !== undefined &&
      (!!error.value || (ages && now.value - receivedAt.value >= 2 * monitorRefreshMs)),
  );
  const state = computed<MonitorPanelState>(() => ({
    loading: loading.value,
    error: error.value,
    receivedAt: receivedAt.value,
    stale: stale.value,
  }));

  async function load() {
    if (loading.value) return;
    const request = ++generation;
    requestedAt = Date.now();
    loading.value = true;
    try {
      const result = await query();
      if (request !== generation) return;
      data.value = result;
      receivedAt.value = Date.now();
      error.value = '';
    } catch (reason) {
      if (request === generation) {
        const message = handleError(reason);
        if (request === generation) error.value = message;
      }
    } finally {
      if (request === generation) loading.value = false;
    }
  }

  function reset(keepData = false) {
    ++generation;
    requestedAt = -Infinity;
    loading.value = false;
    error.value = '';
    if (!keepData) {
      data.value = undefined;
      receivedAt.value = undefined;
    }
  }

  function reload() {
    reset(true);
    return load();
  }

  function replace(next: T) {
    data.value = next;
  }

  return {
    data,
    error,
    stale,
    state,
    load,
    reload,
    replace,
    reset,
    due: () => now.value - requestedAt >= monitorRefreshMs,
  };
}
