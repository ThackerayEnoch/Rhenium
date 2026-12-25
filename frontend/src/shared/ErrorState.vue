<script setup lang="ts">
import Button from 'primevue/button';
import Card from 'primevue/card';
import { useRouter } from 'vue-router';
import { appError } from '@/app/errors';

const props = withDefaults(defineProps<{ reload?: () => void }>(), {
  reload: () => window.location.reload(),
});

const router = useRouter();

async function returnHome() {
  const current = router.currentRoute.value;
  if (current.name !== 'Home' || current.fullPath !== '/') await router.push('/');
  if (router.currentRoute.value.name === 'Home') appError.value = false;
}

function reloadPage() {
  props.reload();
}
</script>

<template>
  <div class="mx-auto my-8 w-full max-w-lg px-4" role="alert">
    <Card
      :pt="{
        root: {
          class:
            '!rounded-2xl !border !border-surface-200 dark:!border-surface-800 !bg-surface-0 dark:!bg-surface-900 !shadow-sm',
        },
        body: { class: '!p-8 sm:!p-10' },
        content: { class: '!p-0' },
      }"
    >
      <template #content>
        <div class="flex flex-col items-center text-center">
          <span
            class="mb-5 flex h-14 w-14 items-center justify-center rounded-2xl bg-red-50 text-red-600 ring-1 ring-red-200/80 dark:bg-red-950/50 dark:text-red-400 dark:ring-red-900/60"
            aria-hidden="true"
          >
            <i class="pi pi-exclamation-triangle text-2xl" />
          </span>
          <h1 class="m-0 text-xl font-semibold tracking-tight text-color">页面暂时无法显示</h1>
          <p class="mt-2.5 max-w-sm text-sm leading-relaxed text-muted-color">
            请返回首页后重试。如果问题持续，请联系管理员。
          </p>
          <div class="mt-6 flex flex-wrap items-center justify-center gap-3">
            <Button label="返回首页" icon="pi pi-home" @click="returnHome" />
            <Button
              label="刷新页面"
              icon="pi pi-refresh"
              severity="secondary"
              outlined
              @click="reloadPage"
            />
          </div>
        </div>
      </template>
    </Card>
  </div>
</template>
