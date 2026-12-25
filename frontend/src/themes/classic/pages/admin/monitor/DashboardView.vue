<script setup lang="ts">
import { useNotify } from '@/shared/notify';
import { watch } from 'vue';
import Button from 'primevue/button';
import { useAdminDashboard } from '@/features/admin/monitor';
import DashboardSummary from './DashboardSummary.vue';
import DashboardTrends from './DashboardTrends.vue';
import DashboardContests from './DashboardContests.vue';
import DashboardHealth from './DashboardHealth.vue';
import DashboardLogs from './DashboardLogs.vue';
import DashboardDiagnostics from './DashboardDiagnostics.vue';
import MonitorStatus from './MonitorStatus.vue';

const {
  isToday,
  denied,
  canManage,
  resolvingErrorIds,
  setErrorResolved,
  overview,
  system,
  errors,
  operations,
  diagnostic,
  stuck,
  errorDetail,
  openDiagnostic,
  closeDiagnostic,
  refresh,
  refreshOverview,
} = useAdminDashboard();
const notify = useNotify();
watch(
  denied,
  (value) => {
    if (value) notify.warn('没有权限查看管理仪表盘。');
  },
  { immediate: true },
);
</script>

<template>
  <div class="monitor-dashboard flex w-full min-w-0 flex-col gap-5 pb-8 pr-3 pt-2 md:px-4">
    <header class="flex min-w-0 flex-wrap items-center justify-between gap-3">
      <div class="flex min-w-0 items-center gap-3">
        <div
          class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-emerald-500/10 text-emerald-600 dark:bg-emerald-400/15 dark:text-emerald-400"
          aria-hidden="true"
        >
          <i class="pi pi-objects-column text-lg" />
        </div>
        <div class="min-w-0">
          <h1 class="text-xl font-semibold tracking-tight text-color md:text-2xl">管理仪表盘</h1>
          <p class="text-xs text-muted-color">实时监控判题吞吐、活跃赛事、节点健康与审计动态</p>
        </div>
      </div>
      <Button
        v-if="!denied"
        label="刷新仪表盘"
        icon="pi pi-refresh"
        severity="secondary"
        outlined
        size="small"
        @click="refresh"
      />
    </header>

    <template v-if="!denied">
      <section aria-label="监控概览" class="min-w-0">
        <MonitorStatus :state="overview.state.value" label="监控概览" @retry="refreshOverview" />
        <DashboardSummary
          v-if="overview.data.value"
          :summary="overview.data.value.summary"
          :current-day="isToday"
          :stuck-open="diagnostic === 'stuck'"
          @stuck="openDiagnostic('stuck')"
        />
      </section>

      <DashboardTrends
        v-if="overview.data.value"
        :data="overview.data.value"
        :current-day="isToday"
      />

      <div class="grid min-w-0 items-stretch gap-4 xl:grid-cols-12">
        <DashboardHealth
          :class="overview.data.value ? 'xl:col-span-8' : 'xl:col-span-12'"
          :system="system.data.value"
          :state="system.state.value"
          @retry="system.load"
        />
        <DashboardContests
          v-if="overview.data.value"
          class="xl:col-span-4"
          :contests="overview.data.value.active_contests"
          :total="overview.data.value.summary.active_contest_count"
        />
      </div>

      <DashboardLogs
        :errors="errors.data.value?.items"
        :operations="operations.data.value?.items"
        :error-state="errors.state.value"
        :operation-state="operations.state.value"
        :diagnostic="diagnostic"
        :can-manage="canManage"
        :resolving-error-ids="resolvingErrorIds"
        @error="openDiagnostic"
        @resolve-error="setErrorResolved"
        @retry-errors="errors.load"
        @retry-operations="operations.load"
      />
    </template>
    <div
      v-else
      role="status"
      class="flex flex-col items-center justify-center gap-2 rounded-xl border border-dashed border-surface-200 bg-surface-0 px-6 py-12 text-center text-sm text-muted-color dark:border-surface-800 dark:bg-surface-900"
    >
      <i class="pi pi-lock text-2xl opacity-50" aria-hidden="true" />
      <p>当前账号暂无管理仪表盘访问权限</p>
    </div>

    <DashboardDiagnostics
      :selection="diagnostic"
      :state="diagnostic === 'stuck' ? stuck.state.value : errorDetail.state.value"
      :entries="stuck.data.value"
      :error="errorDetail.data.value"
      :can-manage="canManage"
      :resolving="typeof diagnostic === 'number' ? !!resolvingErrorIds[diagnostic] : false"
      @close="closeDiagnostic"
      @resolve-error="setErrorResolved"
      @retry="diagnostic === 'stuck' ? stuck.load() : errorDetail.load()"
    />
  </div>
</template>

<style scoped>
.monitor-dashboard :deep(:is(button, a, summary):focus-visible) {
  outline: 2px solid var(--p-primary-color);
  outline-offset: 2px;
}
</style>
