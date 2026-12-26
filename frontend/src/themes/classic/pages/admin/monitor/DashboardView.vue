<script setup lang="ts">
import { useNotify } from '@/shared/notify';
import { defineAsyncComponent, ref, watch } from 'vue';
import { RouterLink } from 'vue-router';
import Button from 'primevue/button';
import Dialog from 'primevue/dialog';
import ProgressSpinner from 'primevue/progressspinner';
import { useApiClient } from '@/api/client';
import { isAuthHandled } from '@/api/errors';
import { getContest, type Contest } from '@/features/contests/api';
import { contestError } from '@/features/contests/resource';
import { useAdminDashboard } from '@/features/admin/monitor';
import DashboardSummary from './DashboardSummary.vue';

const ClarificationWorkspace = defineAsyncComponent(
  () => import('../../contests/ClarificationWorkspace.vue'),
);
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
const client = useApiClient();

const clarificationTarget = ref<{ contest_id: number; title: string }>();
const clarificationContest = ref<Contest>();
const clarificationLoading = ref(false);
const clarificationError = ref('');
let clarificationSeq = 0;

async function openContestClarifications(target: { contest_id: number; title: string }) {
  clarificationTarget.value = target;
  clarificationContest.value = undefined;
  clarificationError.value = '';
  clarificationLoading.value = true;
  const req = ++clarificationSeq;
  try {
    const loaded = await getContest(target.contest_id, client);
    if (req !== clarificationSeq) return;
    clarificationContest.value = loaded;
  } catch (reason) {
    if (req !== clarificationSeq) return;
    if (isAuthHandled(reason)) {
      closeContestClarifications();
      return;
    }
    clarificationError.value = contestError(reason);
  } finally {
    if (req === clarificationSeq) clarificationLoading.value = false;
  }
}

function closeContestClarifications() {
  clarificationSeq += 1;
  clarificationTarget.value = undefined;
  clarificationContest.value = undefined;
  clarificationError.value = '';
  clarificationLoading.value = false;
}

watch(
  denied,
  (value) => {
    if (value) {
      closeContestClarifications();
      notify.warn('没有权限查看管理仪表盘。');
    }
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
          @open-clarifications="openContestClarifications"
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

    <Dialog
      :visible="clarificationTarget !== undefined"
      modal
      :draggable="false"
      :style="{ width: '74rem', maxWidth: '96vw' }"
      :close-button-props="{ 'aria-label': '关闭答疑弹窗' }"
      @update:visible="
        (visible) => {
          if (!visible) closeContestClarifications();
        }
      "
    >
      <template #header>
        <div class="flex min-w-0 flex-wrap items-center gap-2.5">
          <span
            class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
            aria-hidden="true"
          >
            <i class="pi pi-comments text-sm" />
          </span>
          <span class="truncate text-base font-semibold text-color">
            {{ clarificationTarget ? `${clarificationTarget.title} · 答疑` : '比赛答疑' }}
          </span>
          <RouterLink
            v-if="clarificationTarget"
            :to="{
              name: 'Clarifications',
              params: { contestId: clarificationTarget.contest_id },
            }"
            class="inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-xs font-medium text-primary hover:bg-primary/10"
            @click="closeContestClarifications"
          >
            <span>完整比赛页</span>
            <i class="pi pi-external-link text-[11px]" aria-hidden="true" />
          </RouterLink>
        </div>
      </template>

      <div
        v-if="clarificationLoading"
        class="flex flex-col items-center justify-center gap-2 py-16"
      >
        <ProgressSpinner style="width: 40px; height: 40px" stroke-width="5" />
        <span class="text-sm text-muted-color">正在加载比赛答疑...</span>
      </div>
      <div
        v-else-if="clarificationError"
        class="flex flex-col items-center justify-center gap-3 py-14 text-center"
      >
        <p class="text-sm text-muted-color">{{ clarificationError }}</p>
        <Button
          v-if="clarificationTarget"
          type="button"
          label="重试"
          size="small"
          severity="secondary"
          outlined
          @click="openContestClarifications(clarificationTarget)"
        />
      </div>
      <div
        v-else-if="clarificationContest && !clarificationContest.can_manage"
        class="flex flex-col items-center justify-center gap-2 py-14 text-center text-muted-color"
      >
        <i class="pi pi-lock text-2xl opacity-50" aria-hidden="true" />
        <p class="text-sm font-medium text-color">当前账号无权管理该比赛的答疑</p>
        <p class="text-xs text-muted-color">
          仅该比赛创建者、协作者或具备全局竞赛管理权限的管理员可查看并回复参赛者答疑。
        </p>
      </div>
      <ClarificationWorkspace
        v-else-if="clarificationContest"
        :key="clarificationContest.id"
        :contest="clarificationContest"
        mode="embedded"
        @activity="refreshOverview"
      />
    </Dialog>
  </div>
</template>

<style scoped>
.monitor-dashboard :deep(:is(button, a, summary):focus-visible) {
  outline: 2px solid var(--p-primary-color);
  outline-offset: 2px;
}
</style>
