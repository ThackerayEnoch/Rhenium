import { watch } from 'vue';
import type { ApiClient } from '@/api/client';
import { unwrap } from '@/api/errors';
import type { AuthSession } from './session';

const KEEPALIVE_INTERVAL_MS = 300_000;

interface KeepaliveCycle {
  active: boolean;
  timer: ReturnType<typeof setTimeout> | undefined;
  inFlight: boolean;
  nextDueAt: number;
}

export function createKeepalive(auth: AuthSession, client: ApiClient) {
  function schedule(cycle: KeepaliveCycle, delay: number) {
    clearTimeout(cycle.timer);
    cycle.timer = setTimeout(() => void tick(cycle), Math.max(0, delay));
  }

  async function tick(cycle: KeepaliveCycle) {
    if (!cycle.active) return;

    const remaining = cycle.nextDueAt - Date.now();
    if (remaining > 0) {
      schedule(cycle, remaining);
      return;
    }
    if (cycle.inFlight) return;

    clearTimeout(cycle.timer);
    cycle.timer = undefined;
    cycle.inFlight = true;
    try {
      unwrap(await client.GET('/api/auth/keepalive', { cache: 'no-store' }));
    } catch {
      // The auth middleware handles session failures. Transient failures retry on the next tick.
    } finally {
      if (cycle.active) {
        cycle.inFlight = false;
        cycle.nextDueAt = Date.now() + KEEPALIVE_INTERVAL_MS;
        schedule(cycle, cycle.nextDueAt - Date.now());
      }
    }
  }

  return watch(
    () => auth.state.status === 'authenticated',
    (active, _, onCleanup) => {
      if (!active) return;
      const cycle: KeepaliveCycle = {
        active: true,
        timer: undefined,
        inFlight: false,
        nextDueAt: Date.now() + KEEPALIVE_INTERVAL_MS,
      };
      const onVisibility = () => {
        if (!document.hidden) void tick(cycle);
      };
      schedule(cycle, cycle.nextDueAt - Date.now());
      document.addEventListener('visibilitychange', onVisibility);
      onCleanup(() => {
        cycle.active = false;
        clearTimeout(cycle.timer);
        document.removeEventListener('visibilitychange', onVisibility);
      });
    },
    { immediate: true, flush: 'sync' },
  );
}
