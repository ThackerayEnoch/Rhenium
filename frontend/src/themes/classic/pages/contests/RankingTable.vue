<script setup lang="ts">
import { onUnmounted, ref, watch } from 'vue';
import { RouterLink } from 'vue-router';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import type { PenaltyUnit, PreparedRankProblem, PreparedRankRow } from './rankingModel';

const DRAG_THRESHOLD_PX = 5;

const props = defineProps<{
  contestId: number;
  rows: readonly PreparedRankRow[];
  problems: readonly PreparedRankProblem[];
  showUsername: boolean;
  penaltyUnit: PenaltyUnit;
  isDesktop: boolean;
  hasActiveFilter: boolean;
  selfUserId?: number;
  selectedRank?: number;
}>();

const first = defineModel<number>('first', { required: true });
const currentPageSize = defineModel<number>('rowsPerPage', { required: true });

const emit = defineEmits<{
  resetFilters: [];
}>();

const isDragging = ref(false);
let cleanupDragListeners: (() => void) | undefined;
let cleanupClickSuppressor: (() => void) | undefined;

function stopDragListeners() {
  cleanupDragListeners?.();
  cleanupDragListeners = undefined;
  isDragging.value = false;
}

function stopClickSuppressor() {
  cleanupClickSuppressor?.();
  cleanupClickSuppressor = undefined;
}

watch(
  () => props.contestId,
  () => {
    stopDragListeners();
    stopClickSuppressor();
  },
  { flush: 'sync' },
);

onUnmounted(() => {
  stopDragListeners();
  stopClickSuppressor();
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
  let rafId: number | undefined;
  let pendingScrollLeft: number | undefined;

  const flushPendingScroll = () => {
    if (pendingScrollLeft !== undefined) {
      container.scrollLeft = pendingScrollLeft;
      pendingScrollLeft = undefined;
      rafId = window.requestAnimationFrame(flushPendingScroll);
      return;
    }
    rafId = undefined;
  };

  const applyScroll = (nextScrollLeft: number) => {
    if (typeof window.requestAnimationFrame !== 'function') {
      container.scrollLeft = nextScrollLeft;
      return;
    }
    if (rafId === undefined) {
      container.scrollLeft = nextScrollLeft;
      rafId = window.requestAnimationFrame(flushPendingScroll);
    } else {
      pendingScrollLeft = nextScrollLeft;
    }
  };

  const onMouseMove = (moveEvent: MouseEvent) => {
    const dx = moveEvent.clientX - startX;
    if (!moved && Math.abs(dx) >= DRAG_THRESHOLD_PX) {
      moved = true;
      isDragging.value = true;
    }
    if (moved) {
      applyScroll(startScrollLeft - dx);
      moveEvent.preventDefault();
    }
  };

  const onMouseUp = () => {
    if (pendingScrollLeft !== undefined) {
      container.scrollLeft = pendingScrollLeft;
      pendingScrollLeft = undefined;
    }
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
    if (rafId !== undefined && typeof window.cancelAnimationFrame === 'function') {
      window.cancelAnimationFrame(rafId);
      rafId = undefined;
    }
    pendingScrollLeft = undefined;
    window.removeEventListener('mousemove', onMouseMove);
    window.removeEventListener('mouseup', onMouseUp);
  };
}

function getRowClass(row: PreparedRankRow) {
  const classes: string[] = [];
  if (row.user_id === props.selfUserId) classes.push('self-user-row');
  if (row.rank === props.selectedRank) classes.push('current-user-row');
  return classes.length ? classes.join(' ') : undefined;
}
</script>

<template>
  <div @mousedown="handleTableMouseDown">
    <DataTable
      :key="`${showUsername}:${isDesktop}`"
      :value="rows as PreparedRankRow[]"
      dataKey="user_id"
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
            @click="emit('resetFilters')"
          />
        </div>
      </template>

      <Column
        field="rank"
        :frozen="isDesktop"
        headerClass="rank-header-cell"
        bodyClass="frozen-body-cell"
        style="width: 64px; min-width: 64px; max-width: 64px; text-align: center"
      >
        <template #header><span class="flex-1 text-center font-bold">排名</span></template>
        <template #body="{ data }">
          <span :class="data.rankBadgeClass">{{ data.rank }}</span>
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
          <span class="block max-w-full truncate" :title="data.username">{{ data.username }}</span>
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
          <span class="block max-w-full truncate" :title="data.nickname">{{ data.nickname }}</span>
        </template>
      </Column>

      <Column
        field="total_penalty_mins"
        :frozen="isDesktop"
        headerClass="rank-header-cell"
        bodyClass="frozen-body-cell"
        style="width: 84px; min-width: 84px; max-width: 84px; text-align: center"
      >
        <template #header><span class="flex-1 text-center font-bold">总时间</span></template>
        <template #body="{ data }">
          <span class="tabular-nums" :title="data.penaltyTooltip">{{
            penaltyUnit === 'hhmm' ? data.penaltyHhmmText : data.penaltyMinutesText
          }}</span>
        </template>
      </Column>

      <Column
        field="solved_count"
        :frozen="isDesktop"
        headerClass="rank-header-cell frozen-divider-col"
        bodyClass="frozen-body-cell frozen-divider-col"
        style="width: 64px; min-width: 64px; max-width: 64px; text-align: center"
      >
        <template #header><span class="flex-1 text-center font-bold">AC</span></template>
        <template #body="{ data }">
          <RouterLink
            v-if="data.submissionsRoute"
            class="font-semibold text-primary hover:underline tabular-nums"
            :to="data.submissionsRoute"
            >{{ data.solved_count }}</RouterLink
          >
        </template>
      </Column>

      <Column
        v-for="(problem, index) in problems"
        :key="problem.problemId"
        headerClass="rank-header-cell rank-problem-col"
        bodyClass="rank-problem-col"
        style="text-align: center; padding: 0; min-width: 84px"
      >
        <template #header>
          <RouterLink
            :to="problem.route"
            :draggable="false"
            class="flex flex-1 flex-col items-center justify-center gap-0.5 rounded px-1 py-0.5 text-color no-underline transition-colors hover:bg-primary/10 hover:text-primary"
            :title="problem.tooltip"
            :aria-label="problem.ariaLabel"
          >
            <span class="text-sm font-bold leading-tight">{{ problem.seqLabel }}</span>
            <span class="text-[11px] font-medium leading-tight text-muted-color tabular-nums">
              {{ problem.acCount }} / {{ problem.scoredCount }}
            </span>
          </RouterLink>
        </template>
        <template #body="{ data }">
          <a
            v-if="data.cells[index]?.href"
            :href="data.cells[index].href"
            :draggable="false"
            target="_blank"
            rel="noopener"
            class="flex h-full min-h-[3.5rem] w-full cursor-pointer flex-col items-center justify-center gap-0.5 px-1.5 py-1 text-center no-underline tabular-nums hover:brightness-95"
            :class="data.cells[index].surfaceClass"
          >
            <span
              v-if="data.cells[index].isFirstBlood"
              class="rounded bg-white/20 px-1.5 text-[10px] font-extrabold leading-4 tracking-wide"
            >
              1st
            </span>
            <span class="text-xs font-bold leading-tight">{{ data.cells[index].primaryText }}</span>
            <span class="text-[11px] leading-tight">{{ data.cells[index].triesText }}</span>
          </a>
          <div
            v-else-if="data.cells[index]"
            class="flex h-full min-h-[3.5rem] w-full flex-col items-center justify-center gap-0.5 px-1.5 py-1 text-center no-underline tabular-nums"
            :class="data.cells[index].surfaceClass"
          >
            <template v-if="data.cells[index].attempts">
              <span
                v-if="data.cells[index].isFirstBlood"
                class="rounded bg-white/20 px-1.5 text-[10px] font-extrabold leading-4 tracking-wide"
              >
                1st
              </span>
              <span class="text-xs font-bold leading-tight">{{
                data.cells[index].primaryText
              }}</span>
              <span class="text-[11px] leading-tight">{{ data.cells[index].triesText }}</span>
            </template>
          </div>
        </template>
      </Column>
    </DataTable>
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
