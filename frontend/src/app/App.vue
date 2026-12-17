<script setup lang="ts">
import { onErrorCaptured } from 'vue';
import { RouterView } from 'vue-router';
import ClassicLayout from '@/themes/classic/ClassicLayout.vue';
import ErrorState from '@/shared/ErrorState.vue';
import LoadingState from '@/shared/LoadingState.vue';
import { appError } from './errors';

onErrorCaptured(() => {
  appError.value = true;
  return false;
});
</script>

<template>
  <ClassicLayout>
    <ErrorState v-if="appError" />
    <Suspense v-else>
      <RouterView />
      <template #fallback>
        <LoadingState />
      </template>
    </Suspense>
  </ClassicLayout>
</template>
