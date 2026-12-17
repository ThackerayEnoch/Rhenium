<script setup lang="ts">
import { onMounted, watch } from 'vue';
import Button from 'primevue/button';
import Toast from 'primevue/toast';
import { useToast } from 'primevue/usetoast';
import ExclamationTriangleIcon from '@primevue/icons/exclamationtriangle';
import { useAuthSession } from '@/features/auth/injection';

const auth = useAuthSession();
const toast = useToast();
const group = 'session';

onMounted(() => {
  watch(
    [() => auth.state.status, () => auth.state.logoutUnconfirmed],
    ([status, logoutUnconfirmed]) => {
      toast.removeGroup(group);

      if (status === 'error') {
        toast.add({
          group,
          data: 'restore',
          severity: 'warn',
          summary: '无法确认登录状态',
          detail: '暂不将其视为已退出。',
          closable: false,
        });
      }
      if (logoutUnconfirmed) {
        toast.add({
          group,
          data: 'logout',
          severity: 'warn',
          summary: '服务端会话撤销未确认',
          detail: '本地已退出。请重试退出；如果问题持续，请联系系统管理员。',
          closable: false,
        });
      }
    },
    { immediate: true },
  );
});
</script>

<template>
  <Toast :group="group">
    <template #message="{ message }">
      <ExclamationTriangleIcon class="p-toast-message-icon" />
      <div class="p-toast-message-text">
        <span class="p-toast-summary">{{ message.summary }}</span>
        <div class="p-toast-detail">{{ message.detail }}</div>
        <Button
          v-if="message.data === 'restore'"
          label="重试"
          severity="secondary"
          text
          :disabled="auth.state.status === 'loading'"
          @click="auth.initialize(true)"
        />
        <Button
          v-else
          label="重试退出"
          severity="secondary"
          text
          :disabled="auth.state.logoutPending"
          @click="auth.logout()"
        />
      </div>
    </template>
  </Toast>
</template>
