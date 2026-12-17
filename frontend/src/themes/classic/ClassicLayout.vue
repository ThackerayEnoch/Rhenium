<script setup lang="ts">
import { onMounted, ref } from 'vue';
import { RouterLink, useRoute, useRouter } from 'vue-router';
import Button from 'primevue/button';
import Message from 'primevue/message';
import { useAuthSession } from '@/features/auth/injection';

const auth = useAuthSession();
const route = useRoute();
const router = useRouter();
const signingOut = ref(false);
const retryingSession = ref(false);
const darkMode = ref(false);
const accountMenuOpen = ref(false);

onMounted(() => {
  darkMode.value = document.documentElement.classList.contains('app-dark');
});

function toggleDarkMode() {
  darkMode.value = !darkMode.value;
  document.documentElement.classList.toggle('app-dark', darkMode.value);
}

async function signOut() {
  if (signingOut.value) return;
  signingOut.value = true;
  await auth.logout();
  await router.replace('/');
  signingOut.value = false;
}

async function retrySession() {
  if (retryingSession.value) return;
  retryingSession.value = true;
  await auth.initialize(true);
  retryingSession.value = false;
}

async function retryLogout() {
  await auth.logout();
}
</script>

<template>
  <div class="classic-shell" :class="{ 'classic-auth-shell': route.meta.authLayout }">
    <header v-if="route.meta.authLayout" class="classic-auth-header">
      <RouterLink class="classic-auth-brand" to="/" aria-label="Rhenium 首页">
        <span class="classic-brand-mark" aria-hidden="true">R</span>
        <span>Rhenium</span>
      </RouterLink>
      <button
        type="button"
        class="classic-auth-theme-toggle"
        :aria-label="darkMode ? '切换浅色模式' : '切换深色模式'"
        @click="toggleDarkMode"
      >
        <i :class="darkMode ? 'pi pi-sun' : 'pi pi-moon'" aria-hidden="true" />
      </button>
    </header>
    <header v-else class="classic-header">
      <RouterLink class="classic-brand" to="/" aria-label="Rhenium 首页">
        <span class="classic-brand-mark" aria-hidden="true">R</span>
        <span>Rhenium OJ</span>
      </RouterLink>
      <nav class="classic-primary-navigation" aria-label="主导航">
        <RouterLink to="/" exact-active-class="is-active">首页</RouterLink>
        <RouterLink to="/ranking" active-class="is-active">排行榜</RouterLink>
      </nav>
      <nav class="classic-header-actions" aria-label="账户导航">
        <div
          v-if="auth.state.status === 'authenticated' && auth.state.user"
          class="classic-account-menu"
        >
          <button
            type="button"
            class="classic-account-trigger"
            :aria-expanded="accountMenuOpen"
            aria-label="打开用户菜单"
            @click="accountMenuOpen = !accountMenuOpen"
          >
            <i class="pi pi-user" aria-hidden="true" />
          </button>
          <div v-if="accountMenuOpen" class="classic-account-dropdown">
            <span class="classic-account-name">{{
              auth.state.user.nickname || auth.state.user.username
            }}</span>
            <RouterLink :to="`/users/${auth.state.user.id}`" @click="accountMenuOpen = false"
              >个人主页</RouterLink
            >
            <RouterLink to="/settings/profile" @click="accountMenuOpen = false"
              >个人资料</RouterLink
            >
            <RouterLink to="/change-password" @click="accountMenuOpen = false">账户安全</RouterLink>
            <Button label="退出" severity="secondary" text :loading="signingOut" @click="signOut" />
          </div>
        </div>
        <span v-else-if="auth.state.logoutPending" class="classic-header-label" aria-live="polite"
          >正在退出…</span
        >
        <template v-else-if="auth.state.status === 'anonymous'">
          <RouterLink to="/login">登录</RouterLink>
          <RouterLink to="/register">注册</RouterLink>
        </template>
        <span v-else class="classic-header-label" aria-live="polite">
          {{ auth.state.status === 'error' ? '会话状态未确认' : '正在确认会话…' }}
        </span>
      </nav>
      <button
        type="button"
        class="classic-auth-theme-toggle classic-global-theme-toggle"
        :aria-label="darkMode ? '切换浅色模式' : '切换深色模式'"
        @click="toggleDarkMode"
      >
        <i :class="darkMode ? 'pi pi-sun' : 'pi pi-moon'" aria-hidden="true" />
      </button>
    </header>

    <div v-if="auth.state.status === 'error'" class="classic-auth-notice">
      <Message severity="warn" :closable="false">
        无法确认登录状态，暂不将其视为已退出。
        <Button
          label="重试"
          severity="secondary"
          text
          :disabled="retryingSession"
          @click="retrySession"
        />
      </Message>
    </div>
    <div v-if="auth.state.logoutUnconfirmed" class="classic-auth-notice">
      <Message severity="warn" :closable="false">
        本地已退出，但服务端会话撤销未确认。请重试退出；如果问题持续，请联系系统管理员。
        <Button
          label="重试退出"
          severity="secondary"
          text
          :disabled="auth.state.logoutPending"
          @click="retryLogout"
        />
      </Message>
    </div>

    <main
      id="main-content"
      :class="[
        route.meta.authLayout ? 'classic-auth-main' : 'classic-main',
        { 'classic-portal-main': route.meta.portalLayout },
      ]"
    >
      <slot />
    </main>

    <footer v-if="!route.meta.authLayout && !route.meta.hideFooter" class="classic-footer">
      Rhenium 在线评测系统
    </footer>
  </div>
</template>
