<script setup lang="ts">
import { RouterLink } from 'vue-router';
import Message from 'primevue/message';
import EmptyState from '@/shared/EmptyState.vue';
import { useAuthSession } from '@/features/auth/injection';

const auth = useAuthSession();
</script>

<template>
  <section class="foundation-page" aria-labelledby="home-title">
    <p class="eyebrow">CLASSIC</p>
    <h1 id="home-title">Rhenium 在线评测系统</h1>
    <template v-if="auth.state.status === 'authenticated' && auth.state.user">
      <p class="lead">欢迎，{{ auth.state.user.nickname || auth.state.user.username }}。</p>
      <Message v-if="!auth.state.user.password_initialized" severity="warn" :closable="false">
        请先设置个人登录密码。 <RouterLink to="/change-password">立即设置</RouterLink>
      </Message>
      <Message severity="info" :closable="false">
        当前迁移批次已接入账户会话；题目、公告和评测等业务页面将按计划接入。
      </Message>
    </template>
    <template v-else>
      <p class="lead">登录后使用 Rhenium 在线评测系统。</p>
      <Message severity="info" :closable="false"> 此页面不展示模拟公告、题目或评测数据。 </Message>
      <EmptyState
        title="业务页面尚未迁移"
        description="公告、题库和评测等流程将在后续批次中接入 Rhenium API。"
      />
    </template>
  </section>
</template>
