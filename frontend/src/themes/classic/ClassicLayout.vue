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
  <div class="flex min-h-screen flex-col bg-surface-ground">
    <header
      v-if="route.meta.authLayout"
      class="fixed left-0 top-0 z-[997] flex h-16 w-full items-center justify-between bg-surface-card px-8"
    >
      <RouterLink
        class="inline-flex items-center gap-2 text-2xl font-medium text-surface-900 no-underline"
        to="/"
        aria-label="Rhenium 首页"
      >
        <span
          class="grid h-8 w-8 place-items-center rounded-lg bg-primary text-primary-contrast"
          aria-hidden="true"
          >R</span
        >
        <span>Rhenium</span>
      </RouterLink>
      <button
        type="button"
        class="inline-flex h-10 w-10 items-center justify-center rounded-full border-0 bg-transparent text-surface-900 transition-colors hover:bg-surface-hover"
        :aria-label="darkMode ? '切换浅色模式' : '切换深色模式'"
        @click="toggleDarkMode"
      >
        <i :class="darkMode ? 'pi pi-sun' : 'pi pi-moon'" aria-hidden="true" />
      </button>
    </header>
    <header
      v-else
      class="fixed left-0 top-0 z-[997] flex h-16 w-full items-center bg-surface-card px-8"
    >
      <RouterLink
        class="inline-flex items-center gap-2 text-xl font-medium text-surface-900 no-underline"
        to="/"
        aria-label="Rhenium 首页"
      >
        <span
          class="grid h-8 w-8 place-items-center rounded-lg bg-primary text-primary-contrast"
          aria-hidden="true"
          >R</span
        >
        <span>Rhenium OJ</span>
      </RouterLink>
      <nav class="mx-auto flex min-w-0 items-center gap-1" aria-label="主导航">
        <RouterLink
          class="inline-flex min-w-28 justify-center px-4 py-2 font-semibold text-surface-700 no-underline hover:text-primary"
          to="/"
          exact-active-class="!text-primary"
          >首页</RouterLink
        >
        <RouterLink
          class="inline-flex min-w-28 justify-center px-4 py-2 font-semibold text-surface-700 no-underline hover:text-primary"
          to="/problems"
          active-class="!text-primary"
          >题库</RouterLink
        >
        <RouterLink
          class="inline-flex min-w-28 justify-center px-4 py-2 font-semibold text-surface-700 no-underline hover:text-primary"
          to="/ranking"
          active-class="!text-primary"
          >排行榜</RouterLink
        >
      </nav>
      <nav class="flex items-center gap-5" aria-label="账户导航">
        <div v-if="auth.state.status === 'authenticated' && auth.state.user" class="relative">
          <button
            type="button"
            class="inline-grid h-9 w-9 place-items-center rounded-full border-0 bg-transparent text-primary hover:bg-primary-50"
            :aria-expanded="accountMenuOpen"
            aria-label="打开用户菜单"
            @click="accountMenuOpen = !accountMenuOpen"
          >
            <i class="pi pi-user" aria-hidden="true" />
          </button>
          <div
            v-if="accountMenuOpen"
            class="absolute right-0 top-[calc(100%+0.5rem)] z-30 grid min-w-48 gap-2 rounded-lg border border-surface bg-surface-card p-3 shadow-lg"
          >
            <span class="px-2 py-1 font-bold text-surface-700">{{
              auth.state.user.nickname || auth.state.user.username
            }}</span>
            <RouterLink
              class="px-2 py-1 text-primary no-underline"
              :to="`/users/${auth.state.user.id}`"
              @click="accountMenuOpen = false"
              >个人主页</RouterLink
            >
            <RouterLink
              class="px-2 py-1 text-primary no-underline"
              to="/settings/profile"
              @click="accountMenuOpen = false"
              >个人资料</RouterLink
            >
            <RouterLink
              class="px-2 py-1 text-primary no-underline"
              to="/change-password"
              @click="accountMenuOpen = false"
              >账户安全</RouterLink
            >
            <Button label="退出" severity="secondary" text :loading="signingOut" @click="signOut" />
          </div>
        </div>
        <span
          v-else-if="auth.state.logoutPending"
          class="text-sm tracking-wide text-surface-500"
          aria-live="polite"
          >正在退出…</span
        >
        <template v-else-if="auth.state.status === 'anonymous'">
          <RouterLink to="/login">登录</RouterLink>
          <RouterLink to="/register">注册</RouterLink>
        </template>
        <span v-else class="text-sm tracking-wide text-surface-500" aria-live="polite">
          {{ auth.state.status === 'error' ? '会话状态未确认' : '正在确认会话…' }}
        </span>
      </nav>
      <button
        type="button"
        class="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-full border-0 bg-transparent text-surface-900 transition-colors hover:bg-surface-hover"
        :aria-label="darkMode ? '切换浅色模式' : '切换深色模式'"
        @click="toggleDarkMode"
      >
        <i :class="darkMode ? 'pi pi-sun' : 'pi pi-moon'" aria-hidden="true" />
      </button>
    </header>

    <div v-if="auth.state.status === 'error'" class="mx-auto mt-4 w-[calc(100%-4rem)] max-w-6xl">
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
    <div v-if="auth.state.logoutUnconfirmed" class="mx-auto mt-4 w-[calc(100%-4rem)] max-w-6xl">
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
      :class="
        route.meta.authLayout
          ? 'w-full flex-1 pt-16'
          : 'mx-auto min-h-screen w-full flex-1 px-8 pb-8 pt-24'
      "
    >
      <slot />
    </main>

    <footer
      v-if="!route.meta.authLayout && !route.meta.hideFooter"
      class="flex items-center justify-center border-t border-surface py-4 text-surface-500"
    >
      Rhenium 在线评测系统
    </footer>
  </div>
</template>
