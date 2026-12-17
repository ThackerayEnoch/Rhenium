<script setup lang="ts">
import { RouterLink } from 'vue-router';
</script>

<template>
  <div class="classic-shell">
    <header class="classic-header">
      <RouterLink class="classic-brand" to="/" aria-label="Rhenium 首页">
        <span class="classic-brand-mark" aria-hidden="true">R</span>
        <span>Rhenium OJ</span>
      </RouterLink>
      <span class="classic-header-label">Classic</span>
    </header>

    <main id="main-content" class="classic-main">
      <slot />
    </main>

    <footer class="classic-footer">Rhenium 在线评测系统</footer>
  </div>
</template>
