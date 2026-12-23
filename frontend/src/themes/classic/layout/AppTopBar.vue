<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import MegaMenu from 'primevue/megamenu';
import type { MegaMenuPassThroughOptions } from 'primevue/megamenu';
import type { MenuItem } from 'primevue/menuitem';
import StyleClass from 'primevue/styleclass';
import { useAuthSession } from '@/features/auth/injection';
import { safeAvatarUrl } from '@/features/portal/api';
import { useSitePresentation } from '@/features/site/sitePresentation';
import { useLayout } from './layout';
import { useAdminMenu } from './admin/menu';

const vStyleclass = StyleClass;
const { toggleDarkMode, isDarkTheme } = useLayout();
const auth = useAuthSession();
const router = useRouter();
const route = useRoute();
const { presentation } = useSitePresentation();
const siteName = computed(() => presentation.value.siteName ?? 'Rhenium');

const activeMenu = computed(() => {
  switch (route.meta.pageId) {
    case 'Home':
      return 'home';
    case 'Problems':
    case 'Problem':
    case 'ContestProblem':
      return 'problems';
    case 'Submissions':
    case 'Submission':
      return 'statuses';
    case 'Contests':
    case 'Contest':
    case 'ContestProblems':
    case 'ContestSubmissions':
    case 'ContestRank':
    case 'ContestAnnouncements':
    case 'Clarifications':
    case 'Clarification':
      return 'homeworks';
    case 'Issues':
    case 'NewIssue':
    case 'Issue':
      return 'issues';
    case 'Ranking':
      return 'ranking';
  }
});
const { firstPage: adminPage } = useAdminMenu();
const items = computed<MenuItem[]>(() => [
  { label: '首页', name: 'home', icon: 'pi pi-home', root: true, route: '/' },
  { label: '题目', name: 'problems', icon: 'pi pi-book', root: true, route: '/problems' },
  {
    label: '评测',
    name: 'statuses',
    icon: 'pi pi-check-circle',
    root: true,
    route: '/submissions',
  },
  { label: '比赛', name: 'homeworks', icon: 'pi pi-trophy', root: true, route: '/contests' },
  { label: '反馈', name: 'issues', icon: 'fas fa-bug', root: true, route: '/issues' },
  { label: '排行榜', name: 'ranking', icon: 'pi pi-chart-bar', root: true, route: '/ranking' },
  adminPage.value
    ? {
        label: '管理',
        name: 'admin',
        icon: 'pi pi-cog',
        root: true,
        route: { name: adminPage.value.page, query: adminPage.value.query },
      }
    : { disabled: true, class: 'hidden lg:block', reserved: true },
]);
const menuAttributes: MegaMenuPassThroughOptions = {
  item: ({ context }) => (context?.item?.reserved ? { 'aria-hidden': 'true' } : {}),
};

const topbar = ref<HTMLDivElement>();
const accountButton = ref<HTMLButtonElement>();
const accountMenu = ref<HTMLDivElement>();
const accountMenuOpen = ref(false);
const signingOut = ref(false);
const user = computed(() => (auth.state.status === 'authenticated' ? auth.state.user : null));
const avatarUrl = computed(() => {
  const account = user.value;
  return safeAvatarUrl(account && 'avatar_url' in account ? account.avatar_url : null);
});
const avatarFailed = ref(false);
watch(avatarUrl, () => (avatarFailed.value = false));

const accountLinkClass =
  'flex w-full items-center px-4 py-2 text-left hover:bg-gray-100 dark:hover:bg-gray-800 transition-colors';

const arrowKeys = new Set(['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown']);

function openMobileMenuButton() {
  return topbar.value?.querySelector<HTMLElement>('.p-megamenu-button[aria-expanded="true"]');
}

function menuKeydown(event: KeyboardEvent) {
  if (!(event.target instanceof Element)) return;
  if (event.target.closest('input, textarea, select, [contenteditable]')) return;

  const menuList = event.target.closest('.p-megamenu-root-list');
  if (arrowKeys.has(event.key) || (event.key === 'Tab' && menuList)) {
    // Keep native scrolling and Tab traversal without PrimeVue moving focus or closing the menu.
    event.stopPropagation();
  } else if (event.key === 'Escape' && (menuList || event.target.closest('.p-megamenu-button'))) {
    const button = openMobileMenuButton();
    if (!button) return;
    event.stopPropagation();
    button.click();
    button.focus();
  }
}

function menuFocusout(event: FocusEvent) {
  const list = event.target instanceof Element && event.target.closest('.p-megamenu-root-list');
  const next = event.relatedTarget;
  if (list && next instanceof Node && !list.contains(next)) {
    const button = openMobileMenuButton();
    if (button && !button.contains(next)) button.click();
  }
}

function blurMenuFocus() {
  const activeElement = document.activeElement;
  if (activeElement instanceof HTMLElement && topbar.value?.contains(activeElement)) {
    activeElement.blur();
  }
}

function onMenuClick(event: MouseEvent) {
  const link = event.target instanceof Element && event.target.closest('a[href]');
  if (!link) return;
  if (link.closest('.p-megamenu-root-list')) {
    // Close before the item handler can schedule a return of focus to the mobile trigger.
    openMobileMenuButton()?.click();
  }
  blurMenuFocus();
}

watch(() => route.fullPath, blurMenuFocus);

let accountObserver: MutationObserver | undefined;
onMounted(() => {
  if (!accountMenu.value) return;
  accountObserver = new MutationObserver(() => {
    accountMenuOpen.value = !accountMenu.value?.classList.contains('hidden');
  });
  accountObserver.observe(accountMenu.value, { attributes: true, attributeFilter: ['class'] });
});
onUnmounted(() => accountObserver?.disconnect());

function closeAccountMenu(restoreFocus = false) {
  if (!accountMenuOpen.value) return;
  accountButton.value?.click();
  if (restoreFocus) accountButton.value?.focus();
}

async function logout() {
  if (signingOut.value) return;
  closeAccountMenu();
  signingOut.value = true;
  try {
    await auth.logout();
    await router.replace('/login');
  } finally {
    signingOut.value = false;
  }
}
</script>

<template>
  <div ref="topbar" class="fixed top-0 left-0 w-full z-50">
    <MegaMenu
      :model="items"
      :pt="menuAttributes"
      class="p-4 bg-surface-0 layout-topbar"
      aria-label="主导航"
      @keydown.capture="menuKeydown"
      @focusout="menuFocusout"
      @click.capture="onMenuClick"
    >
      <template #start>
        <div
          class="layout-topbar-logo-container ml-3 relative flex items-center"
          style="width: 13rem"
        >
          <RouterLink
            to="/"
            class="layout-topbar-logo flex min-w-0 items-center"
            :aria-label="`${siteName} 首页`"
          >
            <img src="../assets/ujn.svg" alt="Logo" class="w-[21%] h-auto shrink-0" />
            <span class="ml-1 min-w-0 truncate" :title="siteName">{{ siteName }}</span>
            <div
              class="ml-0 h-4 w-[28.6px] text-xs whitespace-nowrap self-end"
              aria-hidden="true"
            ></div>
          </RouterLink>
        </div>
      </template>

      <template #item="{ item }">
        <router-link v-if="item.root" :to="item.route" custom v-slot="{ href, navigate }">
          <a
            :href="href"
            @click="navigate"
            @keydown.enter.stop
            data-pc-section="itemlink"
            :aria-current="activeMenu === item.name ? 'page' : undefined"
            class="flex items-center w-[7rem] cursor-pointer px-4 py-2 overflow-hidden relative font-semibold text-lg uppercase"
            :class="[
              activeMenu === item.name
                ? 'text-[var(--primary-color)]'
                : 'text-gray-700 hover:text-[var(--primary-hover-color)]',
            ]"
          >
            <span class="mx-auto flex items-center gap-2">
              <i v-if="item.icon" :class="item.icon"></i>
              <!-- 图标 -->
              {{ item.label }}
              <!-- 文本 -->
            </span>
          </a>
        </router-link>
        <span v-else-if="item.reserved" class="block h-11 w-[7rem]" aria-hidden="true"></span>
      </template>

      <template #end>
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
          </div>
          <div class="relative" @keydown.esc.stop="closeAccountMenu(true)">
            <button
              v-styleclass="{
                selector: '@next',
                enterFromClass: 'hidden',
                enterActiveClass: 'animate-scalein',
                leaveToClass: 'hidden',
                leaveActiveClass: 'animate-fadeout',
                hideOnOutsideClick: true,
              }"
              ref="accountButton"
              type="button"
              class="layout-topbar-action"
              aria-label="打开用户菜单"
              aria-controls="classic-account-menu"
              :aria-expanded="accountMenuOpen"
            >
              <img
                v-if="avatarUrl && !avatarFailed"
                :src="avatarUrl"
                alt=""
                class="h-8 w-8 rounded-full object-cover"
                @error="avatarFailed = true"
              />
              <i v-else class="pi pi-user" aria-hidden="true"></i>
            </button>
            <div
              id="classic-account-menu"
              ref="accountMenu"
              class="layout-topbar-menu hidden absolute right-0 top-full mt-2 w-48 bg-white dark:bg-gray-900 border rounded shadow-lg z-10"
            >
              <div class="layout-topbar-menu-content flex flex-col p-2">
                <template v-if="user">
                  <div class="mb-1 flex items-center gap-2 border-b border-surface px-3 py-2.5">
                    <img
                      v-if="avatarUrl && !avatarFailed"
                      :src="avatarUrl"
                      alt=""
                      class="h-8 w-8 shrink-0 rounded-full object-cover"
                      @error="avatarFailed = true"
                    />
                    <i v-else class="pi pi-user shrink-0" aria-hidden="true"></i>
                    <div class="flex min-w-0 flex-col">
                      <strong class="truncate text-sm">{{ user.nickname || user.username }}</strong>
                      <small class="truncate text-surface-500 dark:text-surface-400"
                        >@{{ user.username }}</small
                      >
                    </div>
                  </div>
                  <RouterLink
                    :to="`/users/${user.id}`"
                    :class="accountLinkClass"
                    @click="closeAccountMenu()"
                  >
                    <i class="pi pi-user mr-2" aria-hidden="true"></i>
                    <span>个人主页</span>
                  </RouterLink>
                  <RouterLink
                    :to="{ path: `/users/${user.id}`, query: { tab: 'security' } }"
                    :class="accountLinkClass"
                    @click="closeAccountMenu()"
                  >
                    <span>安全设置</span>
                  </RouterLink>
                  <button
                    type="button"
                    :class="accountLinkClass"
                    :disabled="signingOut"
                    @click="logout"
                  >
                    <i class="pi pi-sign-out mr-2" aria-hidden="true"></i>
                    <span>登出</span>
                  </button>
                </template>
                <span v-else-if="auth.state.logoutPending" class="px-4 py-2 text-sm" role="status"
                  >正在退出…</span
                >
                <template v-else-if="auth.state.status === 'anonymous'">
                  <RouterLink to="/login" :class="accountLinkClass" @click="closeAccountMenu()"
                    >登录</RouterLink
                  >
                  <RouterLink to="/register" :class="accountLinkClass" @click="closeAccountMenu()"
                    >注册</RouterLink
                  >
                </template>
                <span v-else class="px-4 py-2 text-sm" role="status">
                  {{ auth.state.status === 'error' ? '会话状态未确认' : '正在确认会话…' }}
                </span>
              </div>
            </div>
          </div>
        </div>
      </template>
    </MegaMenu>
  </div>
</template>
