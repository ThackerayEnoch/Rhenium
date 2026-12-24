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
  permitted,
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
  () => !permitted.value,
  (value) => {
    if (value) notify.warn('没有权限查看管理仪表盘。');
  },
  { immediate: true },
);
</script>

<template>
  <div class="monitor-dashboard flex w-full min-w-0 flex-col gap-4 pb-8 pr-3 pt-2 md:px-4">
    <header class="flex min-w-0 items-center justify-between gap-2">
      <h1 class="flex min-w-0 items-center gap-2 text-xl font-semibold md:text-2xl">
        <i class="pi pi-objects-column text-primary" aria-hidden="true" /> 管理仪表盘
      </h1>
      <Button
        v-if="!denied"
        label="刷新仪表盘"
        icon="pi pi-refresh"
        severity="secondary"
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
      <div class="grid min-w-0 items-stretch gap-4 lg:grid-cols-3">
        <DashboardContests
          v-if="overview.data.value"
          :contests="overview.data.value.active_contests"
          :total="overview.data.value.summary.active_contest_count"
        />
        <DashboardHealth
          :class="overview.data.value ? 'lg:col-span-2' : 'lg:col-span-3'"
          :system="system.data.value"
          :state="system.state.value"
          @retry="system.load"
        />
      </div>

      <DashboardLogs
        :errors="errors.data.value?.items"
        :operations="operations.data.value?.items"
        :error-state="errors.state.value"
        :operation-state="operations.state.value"
        :diagnostic="diagnostic"
        @error="openDiagnostic"
        @retry-errors="errors.load"
        @retry-operations="operations.load"
      />
    </template>

    <DashboardDiagnostics
      :selection="diagnostic"
      :state="diagnostic === 'stuck' ? stuck.state.value : errorDetail.state.value"
      :entries="stuck.data.value"
      :error="errorDetail.data.value"
      @close="closeDiagnostic"
      @retry="diagnostic === 'stuck' ? stuck.load() : errorDetail.load()"
    />
  </div>
</template>

<style scoped>
.monitor-dashboard :deep(:is(button, a, summary):focus-visible) {
  outline: 2px solid var(--p-primary-color);
  outline-offset: 3px;
}
</style>
