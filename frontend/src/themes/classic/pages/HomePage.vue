<script setup lang="ts">
import Message from 'primevue/message';
import EmptyState from '@/shared/EmptyState.vue';
</script>

<template>
  <section class="foundation-page" aria-labelledby="home-title">
    <p class="eyebrow">V01 · CLASSIC FOUNDATION</p>
    <h1 id="home-title">Rhenium 在线评测系统</h1>
    <p class="lead">Vue 前端基础已就绪，业务页面将按已确认的迁移批次逐步接入。</p>
    <Message severity="info" :closable="false">
      此页面是迁移基础壳层，不展示模拟公告、题目或评测数据。
    </Message>
    <EmptyState
      title="业务页面尚未迁移"
      description="登录、公告、题库和评测等流程将在后续批次中接入 Rhenium API。"
    />
  </section>
</template>
