<script setup lang="ts">
import { useApiClient } from '@/api/client';
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue';
import { RouterLink } from 'vue-router';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import ProgressSpinner from 'primevue/progressspinner';
import { useAuthSession } from '@/features/auth/injection';
import { getContestRank } from '@/features/contests/api';
import { useContestResource } from '@/features/contests/resource';
import { sequenceLabel } from './presentation';
import type { RankExportKind } from './rankExport';
import {
  attempts,
  cellSurfaceClass,
  computeFilterCounts,
  computeProblemStats,
  filterRankRows,
  formatElapsedMinutes,
  formatPenalty,
  formatUpdatedTime,
  penaltyTooltip,
  problemHeaderTooltip,
  rankBadgeClass,
  type PenaltyUnit,
  type RankedRow,
  type RankRow,
  type RowFilter,
} from './rankingModel';
import RankingToolbar from './RankingToolbar.vue';

const DRAG_THRESHOLD_PX = 5;

const client = useApiClient();
const {
  contestId,
  canManage,
  contestTitle = '',
} = defineProps<{
  contestId: number;
  canManage: boolean;
  contestTitle?: string;
}>();

const auth = useAuthSession();
const {
  data: rank,
  loading,
  failure,
  reload,
} = useContestResource(
  computed(() => contestId),
  () => getContestRank(contestId, client),
);

const rankedRows = computed<RankedRow[]>(
  () => rank.value?.rows.map((row, index) => ({ ...row, rank: index + 1 })) ?? [],
);
const problemStats = computed(() =>
  computeProblemStats(rank.value?.problems ?? [], rankedRows.value),
);
const filterCounts = computed(() => computeFilterCounts(rankedRows.value));
const searchQuery = ref('');
const rowFilter = ref<RowFilter>('all');
const filteredRows = computed(() =>
  filterRankRows(rankedRows.value, searchQuery.value, rowFilter.value),
);
const hasActiveFilter = computed(
  () => searchQuery.value.trim().length > 0 || rowFilter.value !== 'all',
);
const selfRow = computed(() =>
  rankedRows.value.find(({ user_id }) => user_id === auth.state.user?.id),
);
const selfRank = computed(() => selfRow.value?.rank);
const updatedAtLabel = computed(() => formatUpdatedTime(rank.value?.cached_at));

const first = ref(0);
const currentPageSize = ref(20);
const table = ref<HTMLElement>();
const selectedRank = ref<number>();
const remainingSeconds = ref(0);
const autoRefresh = ref(true);
const showUsername = ref(false);
const penaltyUnit = ref<PenaltyUnit>('minutes');
const isDesktop = ref(true);
const isDragging = ref(false);

let locateTimer: ReturnType<typeof setTimeout> | undefined;
let refreshTimer: ReturnType<typeof setTimeout> | undefined;
let positiveCooldownExpired = false;
let mediaQuery: MediaQueryList | undefined;
let cleanupDragListeners: (() => void) | undefined;
let cleanupClickSuppressor: (() => void) | undefined;

function handleViewportChange(event: MediaQueryListEvent) {
  isDesktop.value = event.matches;
}

onMounted(() => {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return;
  mediaQuery = window.matchMedia('(min-width: 768px)');
  isDesktop.value = mediaQuery.matches;
  mediaQuery.addEventListener?.('change', handleViewportChange);
});

function stopDragListeners() {
  cleanupDragListeners?.();
  cleanupDragListeners = undefined;
  isDragging.value = false;
}

function stopClickSuppressor() {
  cleanupClickSuppressor?.();
  cleanupClickSuppressor = undefined;
}

function clearRefreshCountdown() {
  clearTimeout(refreshTimer);
  refreshTimer = undefined;
  positiveCooldownExpired = false;
  remainingSeconds.value = 0;
}

function maybeTriggerAutoRefresh(targetContestId: number) {
  if (
    !positiveCooldownExpired ||
    !autoRefresh.value ||
    contestId !== targetContestId ||
    loading.value
  ) {
    return;
  }
  positiveCooldownExpired = false;
  void reload();
}

function handleManualReload() {
  positiveCooldownExpired = false;
  void reload();
}

function clearTimers() {
  clearRefreshCountdown();
  clearTimeout(locateTimer);
  locateTimer = undefined;
  selectedRank.value = undefined;
  stopDragListeners();
  stopClickSuppressor();
}

watch(
  () => contestId,
  () => {
    clearTimers();
    autoRefresh.value = true;
    searchQuery.value = '';
    rowFilter.value = 'all';
    first.value = 0;
  },
  { flush: 'sync' },
);

watch(
  [searchQuery, rowFilter],
  () => {
    first.value = 0;
  },
  { flush: 'sync' },
);

onUnmounted(() => {
  clearTimers();
  mediaQuery?.removeEventListener?.('change', handleViewportChange);
});

watch(
  rank,
  (result) => {
    clearRefreshCountdown();
    if (typeof result?.cache_expires_at !== 'string' || typeof result.server_time !== 'string') {
      return;
    }
    const expiresMs = Date.parse(result.cache_expires_at);
    const serverMs = Date.parse(result.server_time);
    if (!Number.isFinite(expiresMs) || !Number.isFinite(serverMs)) return;
    const initialDelayMs = Math.max(0, expiresMs - serverMs);
    if (initialDelayMs <= 0) return;

    const targetContestId = contestId;
    const localExpiresAt = Date.now() + initialDelayMs;

    function tick() {
      const remainingMs = Math.max(0, localExpiresAt - Date.now());
      remainingSeconds.value = Math.ceil(remainingMs / 1000);
      if (remainingMs > 0) {
        refreshTimer = setTimeout(tick, remainingMs % 1000 || 1000);
        return;
      }
      refreshTimer = undefined;
      positiveCooldownExpired = true;
      maybeTriggerAutoRefresh(targetContestId);
    }
    tick();
  },
  { flush: 'sync' },
);

watch(autoRefresh, (enabled) => {
  if (enabled) maybeTriggerAutoRefresh(contestId);
});

function handleTableMouseDown(event: MouseEvent) {
  if (event.button !== 0) return;
  const target = event.target instanceof Element ? event.target : null;
  if (!target?.closest('.rank-problem-col')) return;
  const container = target.closest<HTMLElement>('.p-datatable-table-container');
  if (!container) return;

  stopDragListeners();
  const startX = event.clientX;
  const startScrollLeft = container.scrollLeft;
  let moved = false;

  const onMouseMove = (moveEvent: MouseEvent) => {
    const dx = moveEvent.clientX - startX;
    if (!moved && Math.abs(dx) >= DRAG_THRESHOLD_PX) {
      moved = true;
      isDragging.value = true;
    }
    if (moved) {
      container.scrollLeft = startScrollLeft - dx;
      moveEvent.preventDefault();
    }
  };

  const onMouseUp = () => {
    stopDragListeners();
    if (!moved) return;
    stopClickSuppressor();
    const suppressClick = (clickEvent: MouseEvent) => {
      clickEvent.preventDefault();
      clickEvent.stopPropagation();
      stopClickSuppressor();
    };
    container.addEventListener('click', suppressClick, true);
    const timer = setTimeout(stopClickSuppressor, 0);
    cleanupClickSuppressor = () => {
      clearTimeout(timer);
      container.removeEventListener('click', suppressClick, true);
    };
  };

  window.addEventListener('mousemove', onMouseMove);
  window.addEventListener('mouseup', onMouseUp);
  cleanupDragListeners = () => {
    window.removeEventListener('mousemove', onMouseMove);
    window.removeEventListener('mouseup', onMouseUp);
  };
}

function resetFilters() {
  searchQuery.value = '';
  rowFilter.value = 'all';
  first.value = 0;
}

function getRowClass(row: RankedRow) {
  const classes: string[] = [];
  if (row.user_id === auth.state.user?.id) classes.push('self-user-row');
  if (row.rank === selectedRank.value) classes.push('current-user-row');
  return classes.length ? classes.join(' ') : undefined;
}

async function locate() {
  if (selfRank.value === undefined) return;
  if (!filteredRows.value.some((row) => row.rank === selfRank.value)) {
    searchQuery.value = '';
    rowFilter.value = 'all';
  }
  const index = filteredRows.value.findIndex((row) => row.rank === selfRank.value);
  if (index === -1) return;
  first.value = Math.floor(index / currentPageSize.value) * currentPageSize.value;
  selectedRank.value = selfRank.value;
  clearTimeout(locateTimer);
  locateTimer = setTimeout(() => {
    selectedRank.value = undefined;
  }, 3000);
  await nextTick();
  table.value
    ?.querySelector('tr.current-user-row')
    ?.scrollIntoView({ behavior: 'smooth', block: 'center' });
}

function submissionsFor(userId: number, problemId?: number) {
  return {
    name: 'ContestSubmissions',
    params: { contestId },
    query: { user_id: userId, problem_id: problemId },
  };
}

function problemRoute(displaySeq: number) {
  return { name: 'ContestProblem', params: { contestId, seq: displaySeq } };
}

function cellTarget(row: RankRow, index: number) {
  if (!canManage) return undefined;
  const cell = row.problems[index];
  const problem = rank.value?.problems[index];
  if (cell?.solved_submission_id) {
    return { name: 'Submission', params: { submissionId: cell.solved_submission_id } };
  }
  if (cell?.wrong_tries && problem) return submissionsFor(row.user_id, problem.problem_id);
  return undefined;
}

async function exportRanking(kind: RankExportKind) {
  const result = rank.value;
  if (!canManage || !result) return;
  const [{ buildRankExport }, { writeFileXLSX }] = await Promise.all([
    import('./rankExport'),
    import('xlsx'),
  ]);
  const { workbook, filename } = buildRankExport(result, contestTitle, kind);
  writeFileXLSX(workbook, filename);
}
</script>

<template>
  <div v-if="loading && !rank" class="flex min-h-[16rem] flex-col items-center justify-center">
    <ProgressSpinner
      style="width: 50px; height: 50px"
      strokeWidth="8"
      fill="transparent"
      animationDuration=".5s"
      aria-label="加载排行榜"
    />
    <span class="mt-2 text-muted-color">加载排行榜中...</span>
  </div>
  <div v-else-if="rank" class="rankings w-full space-y-3" ref="table">
    <div
      v-if="selfRow"
      class="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-primary/25 bg-primary/5 px-4 py-2.5 text-sm dark:border-primary/35 dark:bg-primary/10"
    >
      <div class="flex flex-wrap items-center gap-x-4 gap-y-1 text-color">
        <span class="font-medium">
          我的排名 <strong class="text-primary">#{{ selfRow.rank }}</strong>
        </span>
        <span>
          AC
          <strong class="text-emerald-600 dark:text-emerald-400">{{ selfRow.solved_count }}</strong>
        </span>
        <span>
          总罚时
          <strong class="tabular-nums">{{
            formatPenalty(selfRow.total_penalty_mins, penaltyUnit)
          }}</strong>
          <template v-if="penaltyUnit === 'minutes'"> 分钟</template>
        </span>
      </div>
      <Button
        label="定位到我"
        icon="pi pi-map-marker"
        size="small"
        severity="info"
        @click="locate"
      />
    </div>

    <div
      class="overflow-hidden rounded-xl border border-surface-200 bg-surface-0 dark:border-surface-700 dark:bg-surface-900"
      @mousedown="handleTableMouseDown"
    >
      <div
        class="border-b border-surface-200 bg-surface-0 px-3.5 py-2.5 dark:border-surface-700 dark:bg-surface-900"
      >
        <RankingToolbar
          v-model:search-query="searchQuery"
          v-model:row-filter="rowFilter"
          v-model:auto-refresh="autoRefresh"
          v-model:show-username="showUsername"
          v-model:penalty-unit="penaltyUnit"
          :remaining-seconds="remainingSeconds"
          :updated-at-label="updatedAtLabel"
          :cached-at="rank.cached_at"
          :loading="loading"
          :has-self-rank="Boolean(selfRank)"
          :can-manage="canManage"
          :filter-counts="filterCounts"
          @reload="handleManualReload"
          @locate="locate"
          @export="exportRanking"
        />
      </div>

      <DataTable
        :key="`${showUsername}:${isDesktop}`"
        :value="filteredRows"
        class="contest-rank-table w-full"
        :class="{ 'is-dragging': isDragging }"
        tableClass="w-full"
        scrollable
        showGridlines
        paginator
        v-model:first="first"
        v-model:rows="currentPageSize"
        :rowsPerPageOptions="[10, 20, 50, 100]"
        :rowClass="getRowClass"
      >
        <template #empty>
          <div class="flex flex-col items-center justify-center gap-2.5 py-10 text-center">
            <span
              class="flex h-11 w-11 items-center justify-center rounded-full bg-surface-100 text-muted-color dark:bg-surface-800"
              aria-hidden="true"
            >
              <i :class="hasActiveFilter ? 'pi pi-search text-lg' : 'pi pi-trophy text-lg'" />
            </span>
            <p class="m-0 text-sm font-semibold text-color">
              {{ hasActiveFilter ? '没有符合筛选条件的选手' : '暂无排行数据' }}
            </p>
            <p class="m-0 text-xs text-muted-color">
              {{
                hasActiveFilter
                  ? '可调整关键词或清空筛选查看完整榜单。'
                  : '参赛选手加入并提交解答后，排行榜将在此展示。'
              }}
            </p>
            <Button
              v-if="hasActiveFilter"
              label="清空筛选"
              size="small"
              severity="secondary"
              outlined
              @click="resetFilters"
            />
          </div>
        </template>

        <Column
          field="ranking"
          :frozen="isDesktop"
          headerClass="rank-header-cell"
          bodyClass="frozen-body-cell"
          style="width: 64px; min-width: 64px; max-width: 64px; text-align: center"
        >
          <template #header><span class="flex-1 text-center font-bold">排名</span></template>
          <template #body="{ data }">
            <span :class="rankBadgeClass(data.rank)">{{ data.rank }}</span>
          </template>
        </Column>

        <Column
          v-if="showUsername"
          field="username"
          :frozen="isDesktop"
          headerClass="rank-header-cell"
          bodyClass="frozen-body-cell"
          style="width: 112px; min-width: 112px; max-width: 112px; text-align: center"
        >
          <template #header><span class="flex-1 text-center font-bold">用户名</span></template>
          <template #body="{ data }">
            <span class="block max-w-full truncate" :title="data.username">{{
              data.username
            }}</span>
          </template>
        </Column>

        <Column
          field="nickname"
          :frozen="isDesktop"
          headerClass="rank-header-cell"
          bodyClass="frozen-body-cell"
          style="width: 136px; min-width: 136px; max-width: 136px; text-align: center"
        >
          <template #header><span class="flex-1 text-center font-bold">姓名</span></template>
          <template #body="{ data }">
            <span class="block max-w-full truncate" :title="data.nickname">{{
              data.nickname
            }}</span>
          </template>
        </Column>

        <Column
          field="totalPenalty"
          :frozen="isDesktop"
          headerClass="rank-header-cell"
          bodyClass="frozen-body-cell"
          style="width: 84px; min-width: 84px; max-width: 84px; text-align: center"
        >
          <template #header><span class="flex-1 text-center font-bold">总时间</span></template>
          <template #body="{ data }">
            <span class="tabular-nums" :title="penaltyTooltip(data)">{{
              formatPenalty(data.total_penalty_mins, penaltyUnit)
            }}</span>
          </template>
        </Column>

        <Column
          field="solvedCount"
          :frozen="isDesktop"
          headerClass="rank-header-cell frozen-divider-col"
          bodyClass="frozen-body-cell frozen-divider-col"
          style="width: 64px; min-width: 64px; max-width: 64px; text-align: center"
        >
          <template #header><span class="flex-1 text-center font-bold">AC</span></template>
          <template #body="{ data }">
            <router-link
              v-if="data.solved_count != 0"
              class="font-semibold text-primary hover:underline tabular-nums"
              :to="submissionsFor(data.user_id)"
              >{{ data.solved_count }}</router-link
            >
          </template>
        </Column>

        <Column
          v-for="(problem, index) in rank.problems"
          :key="problem.problem_id"
          headerClass="rank-header-cell rank-problem-col"
          bodyClass="rank-problem-col"
          style="text-align: center; padding: 0; min-width: 84px"
        >
          <template #header>
            <RouterLink
              :to="problemRoute(problem.display_seq)"
              :draggable="false"
              class="flex flex-1 flex-col items-center justify-center gap-0.5 rounded px-1 py-0.5 text-color no-underline transition-colors hover:bg-primary/10 hover:text-primary"
              :title="problemHeaderTooltip(problem, problemStats[index])"
              :aria-label="`题目 ${sequenceLabel(problem.display_seq)} ${problem.title}`"
            >
              <span class="text-sm font-bold leading-tight">{{
                sequenceLabel(problem.display_seq)
              }}</span>
              <span class="text-[11px] font-medium leading-tight text-muted-color tabular-nums">
                {{ problemStats[index]?.acCount ?? 0 }} /
                {{ problemStats[index]?.scoredCount ?? 0 }}
              </span>
            </RouterLink>
          </template>
          <template #body="{ data }">
            <template v-if="data.problems[index]">
              <component
                :is="cellTarget(data, index) ? RouterLink : 'div'"
                :to="cellTarget(data, index)"
                :draggable="cellTarget(data, index) ? false : undefined"
                class="flex h-full min-h-[3.5rem] w-full flex-col items-center justify-center gap-0.5 px-1.5 py-1 text-center no-underline tabular-nums"
                :class="[
                  cellSurfaceClass(data.problems[index]),
                  { 'cursor-pointer hover:brightness-95': cellTarget(data, index) },
                ]"
                :target="cellTarget(data, index) ? '_blank' : undefined"
                rel="noopener"
              >
                <template v-if="attempts(data.problems[index])">
                  <span
                    v-if="data.problems[index].is_first_blood"
                    class="rounded bg-white/20 px-1.5 text-[10px] font-extrabold leading-4 tracking-wide"
                  >
                    1st
                  </span>
                  <span
                    v-if="data.problems[index].is_solved"
                    class="text-xs font-bold leading-tight"
                  >
                    {{ formatElapsedMinutes(data.problems[index].solved_time_mins) }}
                  </span>
                  <span v-else class="text-xs font-bold leading-tight">
                    -{{ data.problems[index].wrong_tries }}
                  </span>
                  <span class="text-[11px] leading-tight">
                    {{ attempts(data.problems[index]) }}
                    {{ attempts(data.problems[index]) === 1 ? 'try' : 'tries' }}
                  </span>
                </template>
              </component>
            </template>
          </template>
        </Column>
      </DataTable>
    </div>
  </div>
  <div
    v-else-if="failure"
    class="flex flex-col items-center justify-center gap-3 rounded-lg border border-surface-200 bg-surface-0 px-4 py-8 text-center dark:border-surface-700 dark:bg-surface-900"
  >
    <span
      class="flex h-11 w-11 items-center justify-center rounded-full bg-rose-50 text-rose-600 dark:bg-rose-950/50 dark:text-rose-300"
      aria-hidden="true"
    >
      <i class="pi pi-exclamation-triangle text-lg" />
    </span>
    <p class="m-0 text-sm font-semibold text-color">排行榜加载失败</p>
    <p class="m-0 text-xs text-muted-color">
      {{ failure.message || '网络异常或服务暂不可用，请重试。' }}
    </p>
    <Button label="重试" icon="pi pi-refresh" size="small" severity="secondary" @click="reload()" />
  </div>
</template>

<style>
.contest-rank-table {
  --rank-header-bg: var(--p-surface-50, #f8fafc);
  --rank-header-color: var(--p-text-color, inherit);
  --rank-frozen-bg: var(--p-surface-0, #ffffff);
  --rank-self-bg: #eff6ff;
  --rank-self-accent: #3b82f6;
  --rank-locate-bg: #dbeafe;
  --rank-locate-accent: #2563eb;
  --rank-fb-bg: #059669;
  --rank-ac-bg: #ecfdf5;
  --rank-wa-bg: #fff1f2;
}

.app-dark .contest-rank-table,
.dark .contest-rank-table {
  --rank-header-bg: var(--p-surface-800, #1e293b);
  --rank-header-color: var(--p-text-color, #f1f5f9);
  --rank-frozen-bg: var(--p-surface-900, #111827);
  --rank-self-bg: #172554;
  --rank-self-accent: #60a5fa;
  --rank-locate-bg: #1e3a8a;
  --rank-locate-accent: #93c5fd;
  --rank-fb-bg: #047857;
  --rank-ac-bg: rgba(6, 78, 59, 0.5);
  --rank-wa-bg: rgba(136, 19, 55, 0.5);
}

.contest-rank-table .rank-header-cell {
  background-color: var(--rank-header-bg) !important;
  color: var(--rank-header-color);
}

.contest-rank-table thead th.p-datatable-frozen-column {
  z-index: 4;
}

.contest-rank-table .frozen-body-cell {
  background-color: var(--rank-frozen-bg);
}

.contest-rank-table tbody td.p-datatable-frozen-column {
  z-index: 2;
}

.contest-rank-table .p-datatable-frozen-column.frozen-divider-col {
  box-shadow: 4px 0 8px -4px rgba(15, 23, 42, 0.14);
}

.contest-rank-table .rank-problem-col {
  position: relative;
  z-index: 0;
  cursor: grab;
}

.contest-rank-table tbody td.rank-problem-col {
  padding: 0 !important;
  height: 1px;
  vertical-align: stretch;
}

.contest-rank-table.is-dragging .rank-problem-col,
.contest-rank-table.is-dragging .rank-problem-col * {
  cursor: grabbing !important;
  user-select: none;
}

.contest-rank-table tr.self-user-row > td {
  background-color: var(--rank-self-bg) !important;
}

.contest-rank-table tr.self-user-row > td:first-child {
  box-shadow: inset 3px 0 0 var(--rank-self-accent);
}

.contest-rank-table tr.current-user-row > td {
  background-color: var(--rank-locate-bg) !important;
}

.contest-rank-table tr.current-user-row > td:first-child {
  box-shadow: inset 3px 0 0 var(--rank-locate-accent);
}

.contest-rank-table tbody td.rank-problem-col:has(.rank-cell-fb) {
  background-color: var(--rank-fb-bg) !important;
}

.contest-rank-table tbody td.rank-problem-col:has(.rank-cell-ac) {
  background-color: var(--rank-ac-bg) !important;
}

.contest-rank-table tbody td.rank-problem-col:has(.rank-cell-wa) {
  background-color: var(--rank-wa-bg) !important;
}
</style>
