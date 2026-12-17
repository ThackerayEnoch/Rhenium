<script setup lang="ts">
import Button from 'primevue/button';
import { useRouter } from 'vue-router';

const router = useRouter();
</script>

<template>
  <section
    class="grid justify-items-center gap-3 rounded-lg border border-surface bg-surface-card p-12 text-center"
    aria-labelledby="forbidden-title"
  >
    <p class="m-0 text-7xl font-bold leading-none text-primary">403</p>
    <h1 id="forbidden-title" class="m-0 text-2xl font-bold text-surface-900">没有权限访问此页面</h1>
    <p class="m-0 text-surface-500">请确认当前账号是否具有访问权限。</p>
    <Button label="返回首页" severity="secondary" @click="router.push('/')" />
  </section>
</template>
