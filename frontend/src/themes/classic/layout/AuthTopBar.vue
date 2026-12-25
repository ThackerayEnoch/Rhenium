<script setup lang="ts">
import { useSiteName } from '@/features/site/sitePresentation';
import { useLayout } from './layout';

const { toggleDarkMode, isDarkTheme } = useLayout();
const siteName = useSiteName();
</script>

<template>
  <div class="layout-topbar bg-surface-50 dark:bg-surface-900">
    <div class="layout-topbar-logo-container">
      <router-link to="/" :aria-label="`${siteName} 首页`" class="layout-topbar-logo">
        <img src="../assets/ujn.svg" alt="Logo" style="width: 13%; height: auto" />
        <span class="ml-1 min-w-0 truncate" :title="siteName">{{ siteName }}</span>
      </router-link>
    </div>
    <div class="layout-topbar-actions">
      <div class="layout-config-menu">
        <button
          type="button"
          class="layout-topbar-action"
          :aria-label="isDarkTheme ? '切换浅色模式' : '切换深色模式'"
          @click="toggleDarkMode"
        >
          <i :class="['pi', { 'pi-moon': isDarkTheme, 'pi-sun': !isDarkTheme }]"></i>
        </button>
        <div class="relative hidden h-10 w-10 lg:block" aria-hidden="true"></div>
      </div>
    </div>
  </div>
</template>
