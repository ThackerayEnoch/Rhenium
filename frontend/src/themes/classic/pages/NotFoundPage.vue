<script setup lang="ts">
import Button from 'primevue/button';
import { useRouter } from 'vue-router';

const router = useRouter();
</script>

<template>
  <section
    class="grid justify-items-center gap-3 rounded-lg border border-surface bg-surface-card p-12 text-center"
    aria-labelledby="not-found-title"
  >
    <p class="m-0 text-7xl font-bold leading-none text-primary">404</p>
    <h1 id="not-found-title" class="m-0 text-2xl font-bold text-surface-900">找不到这个页面</h1>
    <p class="m-0 text-surface-500">地址可能已更改，或页面尚未进入迁移批次。</p>
    <Button label="返回首页" severity="secondary" @click="router.push('/')" />
  </section>
</template>
