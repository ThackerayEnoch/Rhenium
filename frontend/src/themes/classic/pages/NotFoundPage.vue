<script setup lang="ts">
import Button from 'primevue/button';
import { useRouter } from 'vue-router';

const router = useRouter();
</script>

<template>
  <section class="state-panel" aria-labelledby="not-found-title">
    <p class="status-code">404</p>
    <h1 id="not-found-title">找不到这个页面</h1>
    <p>地址可能已更改，或页面尚未进入迁移批次。</p>
    <Button label="返回首页" severity="secondary" @click="router.push('/')" />
  </section>
</template>
