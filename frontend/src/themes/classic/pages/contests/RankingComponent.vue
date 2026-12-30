<script setup lang="ts">
import { useApiClient } from '@/api/client';
import { computed, nextTick, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue';
import { useRouter } from 'vue-router';
import Button from 'primevue/button';
import ProgressSpinner from 'primevue/progressspinner';
import { useAuthSession } from '@/features/auth/injection';
import { getContestRank } from '@/features/contests/api';
import { useContestResource } from '@/features/contests/resource';
import type { RankExportKind } from './rankExport';
import {
  areRankSnapshotsEqual,
  filterPreparedRows,
  formatUpdatedTime,
  matchesPreparedRow,
  prepareRankSnapshot,
  type ContestRank,
  type PenaltyUnit,
  type PreparedRankProblem,
  type PreparedRankRow,
  type PreparedRankSnapshot,
  type RankFilterCounts,
  type RankRefreshSnapshot,
  type RowFilter,
} from './rankingModel';
import RankingTable from './RankingTable.vue';
import RankingToolbar from './RankingToolbar.vue';

const SEARCH_DEBOUNCE_MS = 150;
const EMPTY_PROBLEMS: readonly PreparedRankProblem[] = Object.freeze([]);
const EMPTY_ROWS: readonly PreparedRankRow[] = Object.freeze([]);
const EMPTY_COUNTS: Readonly<RankFilterCounts> = Object.freeze({ all: 0, solved: 0, scored: 0 });

const client = useApiClient();
const router = useRouter();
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

const preparedSnapshot = shallowRef<PreparedRankSnapshot>();
const refreshSnapshot = shallowRef<RankRefreshSnapshot>();
let responseSeq = 0;
let lastPreparedContestId: number | undefined;
let lastPreparedCanManage: boolean | undefined;
let lastPreparedRank: ContestRank | undefined;

watch(
  [rank, () => contestId, () => canManage],
  ([result, currentContestId, currentCanManage], [prevResult]) => {
    if (!result) {
      preparedSnapshot.value = undefined;
      refreshSnapshot.value = undefined;
      lastPreparedRank = undefined;
      lastPreparedContestId = undefined;
      lastPreparedCanManage = undefined;
      responseSeq = 0;
      return;
    }
    if (result !== prevResult || refreshSnapshot.value?.contestId !== currentContestId) {
      responseSeq += 1;
      refreshSnapshot.value = Object.freeze({
        contestId: currentContestId,
        seq: responseSeq,
        serverTime: result.server_time,
        cacheExpiresAt: result.cache_expires_at,
        cachedAt: result.cached_at,
        updatedAtLabel: formatUpdatedTime(result.cached_at),
      });
    }
    const canReuse =
      preparedSnapshot.value !== undefined &&
      lastPreparedRank !== undefined &&
      lastPreparedContestId === currentContestId &&
      lastPreparedCanManage === currentCanManage &&
      areRankSnapshotsEqual(lastPreparedRank, result);
    if (canReuse) {
      lastPreparedRank = result;
      return;
    }
    lastPreparedContestId = currentContestId;
    lastPreparedCanManage = currentCanManage;
    lastPreparedRank = result;
    preparedSnapshot.value = prepareRankSnapshot(
      result,
      currentContestId,
      currentCanManage,
      (to) => router.resolve(to).href,
    );
  },
  { immediate: true, flush: 'sync' },
);

const preparedProblems = computed(() => preparedSnapshot.value?.problems ?? EMPTY_PROBLEMS);
const preparedRows = computed(() => preparedSnapshot.value?.rows ?? EMPTY_ROWS);
const filterCounts = computed(() => preparedSnapshot.value?.filterCounts ?? EMPTY_COUNTS);

const searchQuery = ref('');
const debouncedSearchQuery = ref('');
const rowFilter = ref<RowFilter>('all');
const filteredRows = computed(() =>
  filterPreparedRows(preparedRows.value, debouncedSearchQuery.value, rowFilter.value),
);
const hasActiveFilter = computed(
  () => debouncedSearchQuery.value.trim().length > 0 || rowFilter.value !== 'all',
);
const selfUserId = computed(() => auth.state.user?.id);
const selfRow = computed(() =>
  preparedRows.value.find(({ user_id }) => user_id === selfUserId.value),
);
const selfRank = computed(() => selfRow.value?.rank);

const first = ref(0);
const currentPageSize = ref(20);
const table = ref<HTMLElement>();
const selectedRank = ref<number>();
const showUsername = ref(false);
const penaltyUnit = ref<PenaltyUnit>('minutes');
const isDesktop = ref(true);

let locateTimer: ReturnType<typeof setTimeout> | undefined;
let searchDebounceTimer: ReturnType<typeof setTimeout> | undefined;
let mediaQuery: MediaQueryList | undefined;

function handleViewportChange(event: MediaQueryListEvent) {
  isDesktop.value = event.matches;
}

onMounted(() => {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return;
  mediaQuery = window.matchMedia('(min-width: 768px)');
  isDesktop.value = mediaQuery.matches;
  mediaQuery.addEventListener?.('change', handleViewportChange);
});

function clearSearchDebounce() {
  clearTimeout(searchDebounceTimer);
  searchDebounceTimer = undefined;
}

function clearTimers() {
  clearSearchDebounce();
  clearTimeout(locateTimer);
  locateTimer = undefined;
  selectedRank.value = undefined;
}

watch(
  searchQuery,
  (value) => {
    clearSearchDebounce();
    if (value.trim().length === 0) {
      debouncedSearchQuery.value = '';
      return;
    }
    searchDebounceTimer = setTimeout(() => {
      searchDebounceTimer = undefined;
      debouncedSearchQuery.value = value;
    }, SEARCH_DEBOUNCE_MS);
  },
  { flush: 'sync' },
);

watch(
  () => contestId,
  () => {
    clearTimers();
    searchQuery.value = '';
    debouncedSearchQuery.value = '';
    rowFilter.value = 'all';
    first.value = 0;
  },
  { flush: 'sync' },
);

watch(
  [debouncedSearchQuery, rowFilter],
  () => {
    first.value = 0;
  },
  { flush: 'sync' },
);

onUnmounted(() => {
  clearTimers();
  mediaQuery?.removeEventListener?.('change', handleViewportChange);
});

function handleReload() {
  void reload();
}

function resetFilters() {
  clearSearchDebounce();
  searchQuery.value = '';
  debouncedSearchQuery.value = '';
  rowFilter.value = 'all';
  first.value = 0;
}

async function locate() {
  const currentSelf = selfRow.value;
  if (!currentSelf) return;
  clearSearchDebounce();
  const normalized = searchQuery.value.trim().toLowerCase();
  if (!matchesPreparedRow(currentSelf, normalized, rowFilter.value)) {
    searchQuery.value = '';
    debouncedSearchQuery.value = '';
    rowFilter.value = 'all';
  } else if (debouncedSearchQuery.value !== searchQuery.value) {
    debouncedSearchQuery.value = searchQuery.value;
  }
  const index = filteredRows.value.findIndex((row) => row.rank === currentSelf.rank);
  if (index === -1) return;
  first.value = Math.floor(index / currentPageSize.value) * currentPageSize.value;
  selectedRank.value = currentSelf.rank;
  clearTimeout(locateTimer);
  locateTimer = setTimeout(() => {
    selectedRank.value = undefined;
  }, 3000);
  await nextTick();
  table.value
    ?.querySelector('tr.current-user-row')
    ?.scrollIntoView({ behavior: 'smooth', block: 'center' });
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
            penaltyUnit === 'hhmm' ? selfRow.penaltyHhmmText : selfRow.penaltyMinutesText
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
    >
      <div
        class="border-b border-surface-200 bg-surface-0 px-3.5 py-2.5 dark:border-surface-700 dark:bg-surface-900"
      >
        <RankingToolbar
          v-model:search-query="searchQuery"
          v-model:row-filter="rowFilter"
          v-model:show-username="showUsername"
          v-model:penalty-unit="penaltyUnit"
          :contest-id="contestId"
          :refresh-snapshot="refreshSnapshot"
          :loading="loading"
          :has-self-rank="Boolean(selfRank)"
          :can-manage="canManage"
          :filter-counts="filterCounts"
          @reload="handleReload"
          @locate="locate"
          @export="exportRanking"
        />
      </div>

      <RankingTable
        v-model:first="first"
        v-model:rows-per-page="currentPageSize"
        :contest-id="contestId"
        :rows="filteredRows"
        :problems="preparedProblems"
        :show-username="showUsername"
        :penalty-unit="penaltyUnit"
        :is-desktop="isDesktop"
        :has-active-filter="hasActiveFilter"
        :self-user-id="selfUserId"
        :selected-rank="selectedRank"
        @reset-filters="resetFilters"
      />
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
