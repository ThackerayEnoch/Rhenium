<script setup lang="ts">
import { onErrorCaptured } from 'vue';
import { RouterView, useRoute } from 'vue-router';
import Toast from 'primevue/toast';
import AppLayout from '@/themes/classic/layout/AppLayout.vue';
import AuthIndex from '@/themes/classic/layout/AuthIndex.vue';
import SessionAlerts from '@/themes/classic/layout/SessionAlerts.vue';
import 'nprogress/nprogress.css';
import ErrorState from '@/shared/ErrorState.vue';
import LoadingState from '@/shared/LoadingState.vue';
import { appError } from './errors';

const route = useRoute();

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
  <component v-else :is="route.meta.authLayout ? AuthIndex : AppLayout">
    <ErrorState v-if="appError" />
    <Suspense v-else>
      <RouterView />
      <template #fallback>
        <LoadingState />
      </template>
    </Suspense>
  </component>
</template>
