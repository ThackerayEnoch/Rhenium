import { inject, nextTick, type InjectionKey } from 'vue';
import { useToast } from 'primevue/usetoast';

const life = { success: 3000, info: 3500, warn: 4500, error: 5500 };
const duplicateWindow = 500;
const recentByService = new WeakMap<ReturnType<typeof useToast>, Map<string, number>>();
export const toastGroupKey: InjectionKey<string> = Symbol('rhenium-toast-group');

export function contestAlertToastGroup(baseGroup?: string) {
  return baseGroup ? `${baseGroup}-contest-alert` : 'rhenium-contest-alert';
}

export function useToastGroup() {
  return inject(toastGroupKey, undefined);
}

export function useNotify() {
  const toast = useToast();
  const group = useToastGroup();
  const recent = recentByService.get(toast) ?? new Map<string, number>();
  recentByService.set(toast, recent);

  function show(severity: keyof typeof life, message: string, detail?: string) {
    const now = Date.now();
    for (const [key, time] of recent) {
      if (now - time >= duplicateWindow) recent.delete(key);
    }
    const key = JSON.stringify([severity, message, detail]);
    if (!message || recent.has(key)) return;
    recent.set(key, now);

    // Allow the root Toast to mount before messages raised during page setup.
    void nextTick(() =>
      toast.add({ group, severity, summary: message, detail, life: life[severity] }),
    );
  }

  return {
    success: (message: string, detail?: string) => show('success', message, detail),
    info: (message: string, detail?: string) => show('info', message, detail),
    warn: (message: string, detail?: string) => show('warn', message, detail),
    error: (message: string, detail?: string) => show('error', message, detail),
  };
}
