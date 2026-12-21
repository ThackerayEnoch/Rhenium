<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { RouterLink, useRoute } from 'vue-router';
import Breadcrumb from 'primevue/breadcrumb';
import { useAdminMenu } from './menu';

const route = useRoute();
const { firstPage, settingsLinks, trail } = useAdminMenu();
const settingsMenu = ref<HTMLDetailsElement>();
const settingsToggle = ref<HTMLElement>();
watch(
  () => route.name,
  () => {
    if (settingsMenu.value) settingsMenu.value.open = false;
  },
);

function closeSettingsMenu() {
  if (settingsMenu.value) settingsMenu.value.open = false;
  settingsToggle.value?.focus();
}
const home = computed(() =>
  firstPage.value
    ? { icon: 'pi pi-home', route: { name: firstPage.value.page, query: firstPage.value.query } }
    : undefined,
);
const breadcrumbs = computed(() => {
  const branch = trail(route.name);
  switch (route.name) {
    case 'NewProblem':
      return [{ label: '题目管理' }, { label: '创建题目' }];
    case 'EditProblem':
      return [{ label: '题目管理' }, { label: '题目编辑' }];
    case 'Testcases':
      return [{ label: '题目管理' }, { label: '测试点管理' }];
    case 'Rejudge':
      return branch;
    case 'AdminDashboard':
    case 'AdminNotices':
    case 'AdminSiteBasics':
    case 'AdminHomeBanners':
    case 'AdminRegistrationPolicy':
    case 'AdminFeaturePolicy':
      return branch;
    case 'NewContest':
      return [{ label: '比赛管理' }, { label: '创建比赛' }];
    case 'EditContest':
    case 'ContestStats':
      return [];
  }
  return branch.slice(0, -1);
});
</script>

<template>
  <div>
    <Breadcrumb aria-label="管理面包屑" :home="home" :model="breadcrumbs">
      <template #item="{ item, props }">
        <router-link v-if="item.route" v-slot="{ href, navigate }" :to="item.route" custom>
          <a :href="href" v-bind="props.action" @click="navigate">
            <span :class="[item.icon, 'text-color']" />
            <span class="text-primary font-semibold">{{ item.label }}</span>
          </a>
        </router-link>
        <a v-else v-bind="props.action">
          <span class="text-surface-700 dark:text-surface-0">{{ item.label }}</span>
        </a>
      </template>
    </Breadcrumb>
    <details v-if="settingsLinks.length" ref="settingsMenu" class="mx-2 mb-1 lg:hidden">
      <summary
        ref="settingsToggle"
        class="w-fit cursor-pointer rounded px-2 py-1 text-sm font-semibold text-primary focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2"
      >
        系统设置菜单
      </summary>
      <nav
        aria-label="系统设置分组"
        class="mt-1 grid grid-cols-2 gap-1 rounded border border-surface-200 bg-surface-0 p-2 dark:border-surface-700 dark:bg-surface-900"
      >
        <RouterLink
          v-for="group in settingsLinks"
          :key="group.key"
          :to="{ name: group.page }"
          class="min-w-0 break-words rounded px-2 py-2 text-sm text-color hover:bg-surface-100 focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 dark:hover:bg-surface-800"
          exact-active-class="font-semibold underline"
          @click="closeSettingsMenu"
          >{{ group.title }}</RouterLink
        >
      </nav>
    </details>
  </div>
</template>

<style>
@media (max-width: 991px) {
  /* The header disclosure provides these same links where the fixed aside is narrow. */
  aside .layout-menu a[href^='/admin/system-settings/'] {
    display: none;
  }
}
</style>
