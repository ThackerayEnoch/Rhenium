<script setup lang="ts">
import Button from 'primevue/button';
import { useRouter } from 'vue-router';
import { appError } from '@/app/errors';

const router = useRouter();

async function returnHome() {
  const current = router.currentRoute.value;
  if (current.name !== 'Home' || current.fullPath !== '/') await router.push('/');
  if (router.currentRoute.value.name === 'Home') appError.value = false;
}
</script>

<template>
  <section
    class="grid justify-items-center gap-3 rounded-lg border border-surface bg-surface-card p-12 text-center"
    role="alert"
  >
    <div class="m-0 text-5xl font-bold leading-none text-primary" aria-hidden="true">!</div>
    <h1 class="m-0 text-xl font-semibold text-surface-900">页面暂时无法显示</h1>
    <p class="m-0 text-surface-500">请返回首页后重试。如果问题持续，请联系管理员。</p>
    <Button label="返回首页" severity="secondary" @click="returnHome" />
  </section>
</template>
