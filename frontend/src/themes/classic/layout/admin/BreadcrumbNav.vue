<script setup lang="ts">
import { computed } from 'vue';
import { useRoute } from 'vue-router';
import Breadcrumb from 'primevue/breadcrumb';
import { useAdminMenu } from './menu';

const route = useRoute();
const { firstPage, trail } = useAdminMenu();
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
  </div>
</template>
