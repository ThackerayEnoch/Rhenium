<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue';
import { RouterLink } from 'vue-router';
import Button from 'primevue/button';
import Paginator, { type PageState } from 'primevue/paginator';
import type { PenaltyUnit, PreparedRankProblem, PreparedRankRow } from './rankingModel';

const DRAG_THRESHOLD_PX = 5;
const RANK_COL_WIDTH = 64;
const USERNAME_COL_WIDTH = 112;
const NICKNAME_COL_WIDTH = 136;
const PENALTY_COL_WIDTH = 84;
const AC_COL_WIDTH = 64;
const PROBLEM_MIN_WIDTH = 84;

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

const effectiveFirst = computed(() => {
  const total = props.rows.length;
  if (total === 0) return 0;
  if (first.value < total) return Math.max(0, first.value);
  const pageSize = Math.max(1, currentPageSize.value);
  return Math.floor((total - 1) / pageSize) * pageSize;
});

watch(
  effectiveFirst,
  (clamped) => {
    if (first.value !== clamped) {
      first.value = clamped;
    }
  },
  { flush: 'sync' },
);

const pagedRows = computed(() =>
  props.rows.slice(effectiveFirst.value, effectiveFirst.value + currentPageSize.value),
);

const frozenOffsets = computed(() => {
  const usernameOffset = RANK_COL_WIDTH;
  const nicknameOffset = props.showUsername ? RANK_COL_WIDTH + USERNAME_COL_WIDTH : RANK_COL_WIDTH;
  const penaltyOffset = nicknameOffset + NICKNAME_COL_WIDTH;
  const acOffset = penaltyOffset + PENALTY_COL_WIDTH;
  const summaryTotal = acOffset + AC_COL_WIDTH;
  return {
    rank: 0,
    username: usernameOffset,
    nickname: nicknameOffset,
    penalty: penaltyOffset,
    ac: acOffset,
    summaryTotal,
  };
});

const tableWidthStyle = computed(() => {
  const problemCount = props.problems.length;
  if (problemCount === 0) return '100%';
  const minTotalPx = frozenOffsets.value.summaryTotal + problemCount * PROBLEM_MIN_WIDTH;
  return `max(100%, ${minTotalPx}px)`;
});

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

function handlePage(event: PageState) {
  currentPageSize.value = event.rows;
  first.value = event.first;
}

function handleTableMouseDown(event: MouseEvent) {
  if (event.button !== 0) return;
  const target = event.target instanceof Element ? event.target : null;
  if (!target?.closest('.rank-problem-col')) return;
  const container = target.closest<HTMLElement>('.rank-scroll-container');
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
  <div class="contest-rank-table w-full" :class="{ 'is-dragging': isDragging }">
    <div class="rank-scroll-container w-full overflow-x-auto" @mousedown="handleTableMouseDown">
      <table
        class="rank-native-table"
        :class="{ 'rank-table-has-problems': problems.length > 0 }"
        :style="{ width: tableWidthStyle }"
      >
        <colgroup v-if="problems.length > 0">
          <col :style="{ width: `${RANK_COL_WIDTH}px` }" />
          <col v-if="showUsername" :style="{ width: `${USERNAME_COL_WIDTH}px` }" />
          <col :style="{ width: `${NICKNAME_COL_WIDTH}px` }" />
          <col :style="{ width: `${PENALTY_COL_WIDTH}px` }" />
          <col :style="{ width: `${AC_COL_WIDTH}px` }" />
          <col v-for="problem in problems" :key="problem.problemId" />
        </colgroup>

        <thead>
          <tr>
            <th
              scope="col"
              class="rank-header-cell rank-summary-col"
              :class="{ 'rank-frozen-col': isDesktop }"
              :style="isDesktop ? { left: `${frozenOffsets.rank}px` } : undefined"
            >
              <span class="block text-center font-bold">排名</span>
            </th>

            <th
              v-if="showUsername"
              scope="col"
              class="rank-header-cell rank-summary-col"
              :class="{ 'rank-frozen-col': isDesktop }"
              :style="isDesktop ? { left: `${frozenOffsets.username}px` } : undefined"
            >
              <span class="block text-center font-bold">用户名</span>
            </th>

            <th
              scope="col"
              class="rank-header-cell rank-summary-col"
              :class="{ 'rank-frozen-col': isDesktop }"
              :style="isDesktop ? { left: `${frozenOffsets.nickname}px` } : undefined"
            >
              <span class="block text-center font-bold">姓名</span>
            </th>

            <th
              scope="col"
              class="rank-header-cell rank-summary-col"
              :class="{ 'rank-frozen-col': isDesktop }"
              :style="isDesktop ? { left: `${frozenOffsets.penalty}px` } : undefined"
            >
              <span class="block text-center font-bold">总时间</span>
            </th>

            <th
              scope="col"
              class="rank-header-cell rank-summary-col frozen-divider-col"
              :class="{ 'rank-frozen-col': isDesktop }"
              :style="isDesktop ? { left: `${frozenOffsets.ac}px` } : undefined"
            >
              <span class="block text-center font-bold">AC</span>
            </th>

            <th
              v-for="problem in problems"
              :key="problem.problemId"
              scope="col"
              class="rank-header-cell rank-problem-col"
            >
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
            </th>
          </tr>
        </thead>

        <tbody v-if="pagedRows.length > 0">
          <tr
            v-for="row in pagedRows"
            :key="row.user_id"
            v-memo="[
              row,
              showUsername,
              penaltyUnit,
              isDesktop,
              row.user_id === selfUserId,
              row.rank === selectedRank,
            ]"
            :class="getRowClass(row)"
          >
            <td
              class="frozen-body-cell rank-summary-col"
              :class="{ 'rank-frozen-col': isDesktop }"
              :style="isDesktop ? { left: `${frozenOffsets.rank}px` } : undefined"
            >
              <span :class="row.rankBadgeClass">{{ row.rank }}</span>
            </td>

            <td
              v-if="showUsername"
              class="frozen-body-cell rank-summary-col"
              :class="{ 'rank-frozen-col': isDesktop }"
              :style="isDesktop ? { left: `${frozenOffsets.username}px` } : undefined"
            >
              <span class="block max-w-full truncate" :title="row.username">{{
                row.username
              }}</span>
            </td>

            <td
              class="frozen-body-cell rank-summary-col"
              :class="{ 'rank-frozen-col': isDesktop }"
              :style="isDesktop ? { left: `${frozenOffsets.nickname}px` } : undefined"
            >
              <span class="block max-w-full truncate" :title="row.nickname">{{
                row.nickname
              }}</span>
            </td>

            <td
              class="frozen-body-cell rank-summary-col"
              :class="{ 'rank-frozen-col': isDesktop }"
              :style="isDesktop ? { left: `${frozenOffsets.penalty}px` } : undefined"
            >
              <span class="tabular-nums" :title="row.penaltyTooltip">{{
                penaltyUnit === 'hhmm' ? row.penaltyHhmmText : row.penaltyMinutesText
              }}</span>
            </td>

            <td
              class="frozen-body-cell rank-summary-col frozen-divider-col"
              :class="{ 'rank-frozen-col': isDesktop }"
              :style="isDesktop ? { left: `${frozenOffsets.ac}px` } : undefined"
            >
              <RouterLink
                v-if="row.submissionsRoute"
                class="font-semibold text-primary hover:underline tabular-nums"
                :to="row.submissionsRoute"
                >{{ row.solved_count }}</RouterLink
              >
            </td>

            <td
              v-for="(cell, index) in row.cells"
              :key="index"
              class="rank-problem-col"
              :class="cell.tdSurfaceClass"
            >
              <a
                v-if="cell.href"
                :href="cell.href"
                :draggable="false"
                target="_blank"
                rel="noopener"
                class="flex h-full min-h-[3.5rem] w-full cursor-pointer flex-col items-center justify-center gap-0.5 px-1.5 py-1 text-center no-underline tabular-nums hover:brightness-95"
                :class="cell.innerTextClass"
              >
                <span
                  v-if="cell.isFirstBlood"
                  class="rounded bg-white/20 px-1.5 text-[10px] font-extrabold leading-4 tracking-wide"
                >
                  1st
                </span>
                <span class="text-xs font-bold leading-tight">{{ cell.primaryText }}</span>
                <span class="text-[11px] leading-tight">{{ cell.triesText }}</span>
              </a>
              <div
                v-else
                class="flex h-full min-h-[3.5rem] w-full flex-col items-center justify-center gap-0.5 px-1.5 py-1 text-center no-underline tabular-nums"
                :class="cell.innerTextClass"
              >
                <template v-if="cell.attempts">
                  <span
                    v-if="cell.isFirstBlood"
                    class="rounded bg-white/20 px-1.5 text-[10px] font-extrabold leading-4 tracking-wide"
                  >
                    1st
                  </span>
                  <span class="text-xs font-bold leading-tight">{{ cell.primaryText }}</span>
                  <span class="text-[11px] leading-tight">{{ cell.triesText }}</span>
                </template>
              </div>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <div
      v-if="rows.length === 0"
      class="flex flex-col items-center justify-center gap-2.5 border-b border-surface-200 py-10 text-center dark:border-surface-700"
    >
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

    <div class="bg-surface-0 dark:bg-surface-900">
      <Paginator
        :first="effectiveFirst"
        :rows="currentPageSize"
        :totalRecords="rows.length"
        :rowsPerPageOptions="[10, 20, 50, 100]"
        @page="handlePage"
      />
    </div>
  </div>
</template>

<style>
.contest-rank-table {
  --rank-border-color: var(--p-surface-200, #e2e8f0);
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
  --rank-border-color: var(--p-surface-700, #334155);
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

.contest-rank-table .rank-native-table {
  border-collapse: separate;
  border-spacing: 0;
  font-size: 0.875rem;
}

.contest-rank-table .rank-native-table.rank-table-has-problems {
  table-layout: fixed;
}

.contest-rank-table .rank-native-table th,
.contest-rank-table .rank-native-table td {
  box-sizing: border-box;
  border-right: 1px solid var(--rank-border-color);
  border-bottom: 1px solid var(--rank-border-color);
  text-align: center;
  vertical-align: middle;
}

.contest-rank-table .rank-native-table th:last-child,
.contest-rank-table .rank-native-table td:last-child {
  border-right: 0;
}

.contest-rank-table .rank-header-cell {
  background-color: var(--rank-header-bg);
  color: var(--rank-header-color);
  padding: 0.625rem 0.5rem;
}

.contest-rank-table thead th.rank-problem-col {
  padding: 0.375rem 0.25rem;
}

.contest-rank-table .frozen-body-cell {
  background-color: var(--rank-frozen-bg);
  padding: 0.5rem;
}

.contest-rank-table thead th.rank-frozen-col {
  position: sticky;
  z-index: 4;
}

.contest-rank-table tbody td.rank-frozen-col {
  position: sticky;
  z-index: 2;
}

.contest-rank-table .rank-frozen-col.frozen-divider-col {
  box-shadow: 4px 0 8px -4px rgba(15, 23, 42, 0.14);
}

.contest-rank-table .rank-problem-col {
  position: relative;
  z-index: 0;
  cursor: grab;
  min-width: 84px;
}

.contest-rank-table tbody td.rank-problem-col {
  padding: 0;
  height: 1px;
  vertical-align: middle;
}

.contest-rank-table.is-dragging .rank-problem-col,
.contest-rank-table.is-dragging .rank-problem-col * {
  cursor: grabbing !important;
  user-select: none;
}

.contest-rank-table tr.self-user-row > td {
  background-color: var(--rank-self-bg);
}

.contest-rank-table tr.self-user-row > td:first-child {
  box-shadow: inset 3px 0 0 var(--rank-self-accent);
}

.contest-rank-table tr.current-user-row > td {
  background-color: var(--rank-locate-bg);
}

.contest-rank-table tr.current-user-row > td:first-child {
  box-shadow: inset 3px 0 0 var(--rank-locate-accent);
}

.contest-rank-table tbody td.rank-problem-col.rank-cell-fb {
  background-color: var(--rank-fb-bg);
}

.contest-rank-table tbody td.rank-problem-col.rank-cell-ac {
  background-color: var(--rank-ac-bg);
}

.contest-rank-table tbody td.rank-problem-col.rank-cell-wa {
  background-color: var(--rank-wa-bg);
}
</style>
