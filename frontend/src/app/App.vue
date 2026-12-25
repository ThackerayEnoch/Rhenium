<script setup lang="ts">
import { computed, onErrorCaptured, watch } from 'vue';
import { RouterView, useRoute } from 'vue-router';
import Toast from 'primevue/toast';
import Button from 'primevue/button';
import CheckIcon from '@primevue/icons/check';
import ExclamationTriangleIcon from '@primevue/icons/exclamationtriangle';
import InfoCircleIcon from '@primevue/icons/infocircle';
import TimesCircleIcon from '@primevue/icons/timescircle';
import { useAuthSession } from '@/features/auth/injection';
import { isAdminPage } from '@/features/admin/access';
import { formatDocumentTitle } from '@/features/site/pageTitle';
import { useSiteName } from '@/features/site/sitePresentation';
import AdminLayout from '@/themes/classic/layout/admin/AdminLayout.vue';
import AppLayout from '@/themes/classic/layout/AppLayout.vue';
import AuthIndex from '@/themes/classic/layout/AuthIndex.vue';
import SessionAlerts from '@/themes/classic/layout/SessionAlerts.vue';
import 'nprogress/nprogress.css';
import ErrorState from '@/shared/ErrorState.vue';
import LoadingState from '@/shared/LoadingState.vue';
import { useToastGroup } from '@/shared/notify';
import { appError } from './errors';

const route = useRoute();
const auth = useAuthSession();
const toastGroup = useToastGroup();
const siteName = useSiteName();
watch(
  [siteName, () => route.meta.pageId],
  ([name, pageId]) => {
    document.title = formatDocumentTitle(pageId, name);
  },
  { immediate: true },
);
const toastIcons = {
  success: CheckIcon,
  info: InfoCircleIcon,
  warn: ExclamationTriangleIcon,
  error: TimesCircleIcon,
};
const layout = computed(() => {
  if (route.meta.authLayout) return AuthIndex;
  if (isAdminPage(route.meta.pageId)) return AdminLayout;
  return AppLayout;
});

onErrorCaptured(() => {
  appError.value = true;
  return false;
});
</script>

<template>
  <Toast
    :group="toastGroup"
    position="top-center"
    :auto-z-index="false"
    :close-button-props="{ autofocus: false }"
    :pt="{ root: { class: 'rhenium-toast-root', style: { top: '5.25rem' } } }"
  >
    <template #message="{ message }">
      <component
        :is="toastIcons[message.severity as keyof typeof toastIcons] ?? InfoCircleIcon"
        class="p-toast-message-icon"
        aria-hidden="true"
      />
      <div class="p-toast-message-text">
        <span class="p-toast-summary">{{ message.summary }}</span>
        <div v-if="message.detail" class="p-toast-detail">{{ message.detail }}</div>
        <Button
          v-if="message.data?.kind === 'session-restore'"
          label="重试"
          severity="secondary"
          text
          :disabled="auth.state.status === 'loading'"
          @click="auth.initialize(true)"
        />
        <Button
          v-else-if="message.data?.kind === 'session-logout'"
          label="重试退出"
          severity="secondary"
          text
          :disabled="auth.state.logoutPending"
          @click="auth.logout()"
        />
      </div>
    </template>
  </Toast>
  <SessionAlerts />
  <RouterView v-if="route.meta.pageId === 'NotFound' && !appError" />
  <component v-else :is="layout">
    <ErrorState v-if="appError" />
    <Suspense v-else>
      <RouterView />
      <template #fallback>
        <LoadingState />
      </template>
    </Suspense>
  </component>
</template>

<style>
.p-toast.p-toast-top-center.rhenium-toast-root {
  z-index: 2000;
  max-width: calc(100vw - 2rem);
  overflow-wrap: anywhere;
}
</style>
