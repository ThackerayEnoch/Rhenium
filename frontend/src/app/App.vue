<script setup lang="ts">
import { computed, onErrorCaptured } from 'vue';
import { RouterView, useRoute } from 'vue-router';
import Toast from 'primevue/toast';
import { isAdminPage } from '@/features/admin/access';
import AdminLayout from '@/themes/classic/layout/admin/AdminLayout.vue';
import AppLayout from '@/themes/classic/layout/AppLayout.vue';
import AuthIndex from '@/themes/classic/layout/AuthIndex.vue';
import SessionAlerts from '@/themes/classic/layout/SessionAlerts.vue';
import 'nprogress/nprogress.css';
import ErrorState from '@/shared/ErrorState.vue';
import LoadingState from '@/shared/LoadingState.vue';
import { appError } from './errors';

const route = useRoute();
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
  <Toast />
  <Toast position="bottom-right" group="bl" />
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
