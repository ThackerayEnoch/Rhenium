<script setup lang="ts">
import { onMounted, onScopeDispose, watch } from 'vue';
import { useToast } from 'primevue/usetoast';
import type { ToastMessageOptions } from 'primevue/toast';
import { useAuthSession } from '@/features/auth/injection';
import { useToastGroup } from '@/shared/notify';

const auth = useAuthSession();
const toast = useToast();
const group = useToastGroup();
let restoreMsg: ToastMessageOptions | undefined;
let logoutMsg: ToastMessageOptions | undefined;

onMounted(() => {
  watch(
    () => auth.state.status,
    (status) => {
      if (status === 'error' && !restoreMsg) {
        restoreMsg = {
          group,
          data: { kind: 'session-restore' },
          severity: 'warn',
          summary: '无法确认登录状态',
          detail: '暂不将其视为已退出。',
          closable: false,
        };
        toast.add(restoreMsg);
      } else if (restoreMsg && status !== 'loading' && status !== 'error') {
        toast.remove(restoreMsg);
        restoreMsg = undefined;
      }
    },
    { immediate: true },
  );
  watch(
    () => auth.state.logoutUnconfirmed,
    (unconfirmed) => {
      if (unconfirmed) {
        logoutMsg = {
          group,
          data: { kind: 'session-logout' },
          severity: 'warn',
          summary: '服务端会话撤销未确认',
          detail: '本地已退出。请重试退出；如果问题持续，请联系系统管理员。',
          closable: false,
        };
        toast.add(logoutMsg);
      } else if (logoutMsg) {
        toast.remove(logoutMsg);
        logoutMsg = undefined;
      }
    },
    { immediate: true },
  );
});

onScopeDispose(() => {
  if (restoreMsg) toast.remove(restoreMsg);
  if (logoutMsg) toast.remove(logoutMsg);
});
</script>

<template>
  <!-- The root Toast renders these messages. -->
</template>
