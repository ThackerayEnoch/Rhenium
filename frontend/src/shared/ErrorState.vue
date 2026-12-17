<script setup lang="ts">
import Button from 'primevue/button';
import { useRouter } from 'vue-router';
import { appError } from '@/app/errors';

const router = useRouter();

function returnHome() {
  appError.value = false;
  void router.push('/');
}
</script>

<template>
  <section class="state-panel state-panel-error" role="alert">
    <div class="state-icon" aria-hidden="true">!</div>
    <h1>页面暂时无法显示</h1>
    <p>请返回首页后重试。如果问题持续，请联系管理员。</p>
    <Button label="返回首页" severity="secondary" @click="returnHome" />
  </section>
</template>
