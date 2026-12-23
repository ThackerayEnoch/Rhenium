<script setup lang="ts">
import { useNotify } from '@/shared/notify';
import { watch } from 'vue';
import Button from 'primevue/button';
import Card from 'primevue/card';
import { useAdminDashboard } from '@/features/admin/monitor';
import { quantity, utcOffset } from '@/features/admin/monitorPresentation';
import DashboardSummary from './DashboardSummary.vue';
import DashboardTrends from './DashboardTrends.vue';
import DashboardContests from './DashboardContests.vue';
import DashboardHealth from './DashboardHealth.vue';
import DashboardLogs from './DashboardLogs.vue';
import DashboardDiagnostics from './DashboardDiagnostics.vue';
import MonitorStatus from './MonitorStatus.vue';

const {
  calendar,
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
  <div
    class="monitor-dashboard mx-auto flex w-full min-w-0 max-w-[92rem] flex-col gap-4 pb-8 pr-3 pt-2 md:px-4"
  >
    <header class="flex min-w-0 flex-wrap items-center justify-between gap-2">
      <div class="min-w-0">
        <h1 class="text-xl font-semibold md:text-2xl">管理仪表盘</h1>
        <p v-if="!denied" class="mt-1 text-sm text-muted-color">
          本地日 {{ calendar.day }} · {{ utcOffset(calendar.offset) }}
        </p>
      </div>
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
      <div class="grid min-w-0 items-start gap-4 lg:grid-cols-[minmax(0,1fr)_minmax(0,2fr)]">
        <DashboardContests
          v-if="overview.data.value"
          :contests="overview.data.value.active_contests"
          :total="overview.data.value.summary.active_contest_count"
        />
        <DashboardHealth
          :system="system.data.value"
          :state="system.state.value"
          @retry="system.load"
        />
      </div>
      <Card v-if="overview.data.value" class="min-w-0">
        <template #content>
          <details>
            <summary class="w-fit cursor-pointer font-semibold">站点规模</summary>
            <dl class="mt-3 grid grid-cols-2 gap-3 text-sm md:grid-cols-3 xl:grid-cols-5">
              <div>
                <dt class="text-muted-color">账户总数</dt>
                <dd>{{ quantity(overview.data.value.summary.total_users, '个') }}</dd>
              </div>
              <div>
                <dt class="text-muted-color">题目总数</dt>
                <dd>{{ quantity(overview.data.value.summary.total_problems, '道') }}</dd>
              </div>
              <div>
                <dt class="text-muted-color">公开题目</dt>
                <dd>{{ quantity(overview.data.value.summary.public_problems, '道') }}</dd>
              </div>
              <div>
                <dt class="text-muted-color">累计提交</dt>
                <dd>{{ quantity(overview.data.value.summary.total_submissions, '份') }}</dd>
              </div>
              <div>
                <dt class="text-muted-color">累计通过</dt>
                <dd>{{ quantity(overview.data.value.summary.total_accepted, '份') }}</dd>
              </div>
            </dl>
          </details>
        </template>
      </Card>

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
