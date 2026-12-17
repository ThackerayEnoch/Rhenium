<script setup lang="ts">
import Button from 'primevue/button';
import { useRouter } from 'vue-router';

const router = useRouter();
</script>

<template>
  <section class="state-panel" aria-labelledby="forbidden-title">
    <p class="status-code">403</p>
    <h1 id="forbidden-title">没有权限访问此页面</h1>
    <p>请确认当前账号是否具有访问权限。</p>
    <Button label="返回首页" severity="secondary" @click="router.push('/')" />
  </section>
</template>
