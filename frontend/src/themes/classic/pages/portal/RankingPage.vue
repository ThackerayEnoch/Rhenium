<script setup lang="ts">
import Avatar from 'primevue/avatar';
import Button from 'primevue/button';
import Card from 'primevue/card';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import Paginator from 'primevue/paginator';
import ProgressBar from 'primevue/progressbar';
import Skeleton from 'primevue/skeleton';
import Tag from 'primevue/tag';
import { computed, ref } from 'vue';
import { RouterLink, useRouter } from 'vue-router';
import { safeAvatarUrl, type RankingPage } from '@/features/portal/api';
import { useRanking } from '@/features/portal/ranking';

type RankingItem = RankingPage['items'][number];

const router = useRouter();
const {
  rows,
  total,
  page,
  pageSize,
  loading,
  failed,
  currentUserId,
  mySummary,
  myProfileLoading,
  myRankPage,
  loadRanking,
  refresh,
  goToPage,
} = useRanking();

const tableContainer = ref<HTMLElement>();

const medalClasses = [
  '!bg-amber-500/15 !text-amber-700 dark:!bg-amber-400/20 dark:!text-amber-300',
  '!bg-slate-500/15 !text-slate-700 dark:!bg-slate-400/20 dark:!text-slate-200',
  '!bg-orange-500/15 !text-orange-700 dark:!bg-orange-400/20 dark:!text-orange-300',
];

const sideCardPt = {
  root: {
    class: 'min-w-0 !rounded-xl !border !border-surface-200 dark:!border-surface-800 !shadow-sm',
  },
  body: { class: '!p-4 sm:!p-5' },
  content: { class: '!p-0' },
};

const dateFormat = new Intl.DateTimeFormat('zh-CN', { dateStyle: 'short', timeStyle: 'short' });

const rangeLabel = computed(() => {
  if (loading.value || failed.value || rows.value.length === 0) return '全部排名';
  const first = rows.value[0]?.rank ?? (page.value - 1) * pageSize + 1;
  const last = rows.value[rows.value.length - 1]?.rank ?? first + rows.value.length - 1;
  return `第 ${first} – ${last} 名`;
});

const pageTopSolved = computed(() => {
  if (loading.value || failed.value || rows.value.length === 0) return null;
  return rows.value.reduce((max, item) => Math.max(max, item.solved_count), 0);
});

const pageAvgRate = computed(() => {
  if (loading.value || failed.value || rows.value.length === 0) return null;
  const sum = rows.value.reduce((acc, item) => acc + acRate(item), 0);
  return (sum / rows.value.length).toFixed(1);
});

const myAcRate = computed(() => {
  const s = mySummary.value;
  if (!s || s.submission_count <= 0) return 0;
  return Number(((s.ac_count / s.submission_count) * 100).toFixed(1));
});

const myPercentile = computed(() => {
  const rank = mySummary.value?.rank;
  if (rank == null || rank <= 0 || total.value <= 0) return null;
  const pct = Math.min(100, Math.max(0.1, (rank / total.value) * 100));
  return pct < 1 ? pct.toFixed(1) : pct.toFixed(1);
});

function acRate({
  ac_count,
  submission_count,
}: Pick<RankingItem, 'ac_count' | 'submission_count'>) {
  return submission_count > 0 ? Number(((ac_count / submission_count) * 100).toFixed(1)) : 0;
}

function avatarInitial(nickname: string) {
  const trimmed = nickname.trim();
  return trimmed ? Array.from(trimmed)[0]?.toUpperCase() : undefined;
}

function isCurrentUser(userId: number) {
  return currentUserId.value !== null && currentUserId.value === userId;
}

function rowClass(data: RankingItem) {
  return isCurrentUser(data.id)
    ? '!bg-emerald-500/[0.06] dark:!bg-emerald-400/[0.09] ranking-current-row'
    : undefined;
}

function locateMe() {
  const targetPage = myRankPage.value;
  if (targetPage === null) return;
  if (targetPage !== page.value) {
    goToPage(targetPage);
    return;
  }
  tableContainer.value
    ?.querySelector('.ranking-current-row')
    ?.scrollIntoView({ behavior: 'smooth', block: 'center' });
}

function openMyProfile() {
  if (currentUserId.value !== null) {
    void router.push(`/users/${currentUserId.value}`);
  }
}

const leftHeaderPt = {
  columnTitle: { class: 'whitespace-nowrap' },
};

const rightHeaderPt = {
  columnHeaderContent: { class: 'justify-end' },
  columnTitle: { class: 'whitespace-nowrap' },
  bodyCell: { class: '!text-right' },
};
</script>

<template>
  <section class="w-full min-w-0" aria-labelledby="ranking-title" :aria-busy="loading">
    <div class="grid min-w-0 items-start gap-5 lg:grid-cols-12">
      <!-- Left 9 cols: Primary Leaderboard Card -->
      <div
        ref="tableContainer"
        class="min-w-0 overflow-hidden rounded-xl border border-surface-200 bg-surface-0 shadow-sm dark:border-surface-800 dark:bg-surface-900 lg:col-span-9"
      >
        <header
          class="flex min-w-0 flex-wrap items-center justify-between gap-3 border-b border-surface-200/80 px-4 py-3.5 dark:border-surface-800 sm:px-5"
        >
          <div class="flex min-w-0 items-center gap-3">
            <div
              class="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-emerald-500/10 text-emerald-600 dark:bg-emerald-400/15 dark:text-emerald-400"
              aria-hidden="true"
            >
              <i class="pi pi-trophy text-base" />
            </div>
            <div class="min-w-0">
              <h1
                id="ranking-title"
                class="text-lg font-semibold tracking-tight text-color sm:text-xl"
              >
                用户排行榜
              </h1>
              <p class="text-xs text-muted-color tabular-nums">
                {{ rangeLabel }} · 点击用户可查看公开主页
              </p>
            </div>
          </div>

          <div class="flex flex-wrap items-center gap-2">
            <Tag
              v-if="!failed && (!loading || total > 0)"
              severity="success"
              icon="pi pi-users"
              :value="`共 ${total.toLocaleString('zh-CN')} 人`"
              class="!text-xs tabular-nums"
            />
            <Button
              label="刷新"
              icon="pi pi-refresh"
              severity="secondary"
              outlined
              size="small"
              :disabled="loading"
              @click="refresh"
            />
          </div>
        </header>

        <DataTable
          :value="loading || failed ? [] : rows"
          data-key="id"
          row-hover
          :row-class="rowClass"
          table-style="min-width: 44rem"
          :pt="{
            headerRow: { class: 'text-xs' },
            tbody: { class: 'divide-y divide-surface-200/70 dark:divide-surface-800/80' },
          }"
        >
          <Column header="排名" :pt="leftHeaderPt" class="w-20">
            <template #body="{ data }">
              <Tag
                v-if="data.rank <= 3"
                icon="pi pi-trophy"
                :value="String(data.rank)"
                :class="medalClasses[data.rank - 1]"
                class="!rounded-full !px-2.5 !py-1 !text-xs font-semibold tabular-nums"
              />
              <span v-else class="pl-1.5 text-sm font-semibold text-muted-color tabular-nums">
                #{{ data.rank }}
              </span>
            </template>
          </Column>

          <Column header="用户" :pt="leftHeaderPt" class="min-w-44">
            <template #body="{ data }">
              <RouterLink
                class="group inline-flex min-w-0 items-center gap-2.5 rounded-lg text-inherit focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary"
                :to="`/users/${data.id}`"
              >
                <Avatar
                  :image="safeAvatarUrl(data.avatar_url) ?? undefined"
                  :label="safeAvatarUrl(data.avatar_url) ? undefined : avatarInitial(data.nickname)"
                  :icon="
                    safeAvatarUrl(data.avatar_url) || avatarInitial(data.nickname)
                      ? undefined
                      : 'pi pi-user'
                  "
                  shape="circle"
                  aria-hidden="true"
                  class="shrink-0 !bg-emerald-500/10 !text-xs font-semibold !text-emerald-700 dark:!bg-emerald-400/15 dark:!text-emerald-300"
                  :pt="{ image: { alt: '', width: 32, height: 32 } }"
                />
                <strong
                  class="min-w-0 break-words text-sm font-semibold text-color transition-colors group-hover:text-primary"
                >
                  {{ data.nickname }}
                </strong>
                <Tag
                  v-if="isCurrentUser(data.id)"
                  severity="success"
                  value="我"
                  class="shrink-0 !rounded-full !px-2 !py-0.5 !text-[11px]"
                />
              </RouterLink>
            </template>
          </Column>

          <Column field="solved_count" header="已解决" :pt="rightHeaderPt" class="w-24">
            <template #body="{ data }">
              <span class="text-base font-bold text-emerald-600 tabular-nums dark:text-emerald-400">
                {{ data.solved_count.toLocaleString('zh-CN') }}
              </span>
            </template>
          </Column>

          <Column field="submission_count" header="总提交" :pt="rightHeaderPt" class="w-24">
            <template #body="{ data }">
              <span class="text-sm text-muted-color tabular-nums">
                {{ data.submission_count.toLocaleString('zh-CN') }}
              </span>
            </template>
          </Column>

          <Column field="ac_count" header="AC" :pt="rightHeaderPt" class="w-20">
            <template #body="{ data }">
              <span class="text-sm font-medium text-color tabular-nums">
                {{ data.ac_count.toLocaleString('zh-CN') }}
              </span>
            </template>
          </Column>

          <Column header="通过率" :pt="rightHeaderPt" class="w-40">
            <template #body="{ data }">
              <div class="ml-auto flex w-32 items-center gap-2">
                <ProgressBar
                  :value="acRate(data)"
                  :show-value="false"
                  aria-label="通过率"
                  class="!h-1.5 flex-1"
                />
                <span class="w-11 text-right text-xs font-medium text-muted-color tabular-nums">
                  {{ acRate(data).toFixed(1) }}%
                </span>
              </div>
            </template>
          </Column>

          <Column header="最近解题" :pt="rightHeaderPt" class="w-40">
            <template #body="{ data }">
              <time
                v-if="data.last_solved_at"
                :datetime="data.last_solved_at"
                class="whitespace-nowrap text-xs text-muted-color tabular-nums"
              >
                {{ dateFormat.format(new Date(data.last_solved_at)) }}
              </time>
              <span v-else class="text-xs text-muted-color">—</span>
            </template>
          </Column>

          <template #empty>
            <div v-if="loading" class="space-y-3 px-2 py-4" role="status" aria-label="加载排行榜">
              <div v-for="line in 6" :key="line" class="flex items-center gap-4">
                <Skeleton width="3rem" height="1.5rem" border-radius="999px" />
                <Skeleton shape="circle" size="2rem" />
                <Skeleton width="8rem" height="1rem" />
                <Skeleton class="ml-auto" width="12rem" height="1rem" />
              </div>
            </div>
            <div v-else-if="failed" class="flex flex-col items-center gap-3 py-10 text-center">
              <i class="pi pi-exclamation-circle text-2xl text-red-500/80" aria-hidden="true" />
              <p class="text-sm text-muted-color">排行榜加载失败，请稍后重试</p>
              <Button
                label="重试"
                icon="pi pi-refresh"
                severity="secondary"
                outlined
                size="small"
                @click="loadRanking"
              />
            </div>
            <div
              v-else
              class="flex flex-col items-center justify-center gap-2 py-10 text-sm text-muted-color"
            >
              <i class="pi pi-trophy text-2xl opacity-40" aria-hidden="true" />
              <span>暂无排行数据</span>
            </div>
          </template>
        </DataTable>

        <div v-if="total > pageSize" class="border-t border-surface-200/80 dark:border-surface-800">
          <Paginator
            :first="(page - 1) * pageSize"
            :rows="pageSize"
            :total-records="total"
            :always-show="false"
            :template="{
              '640px': 'PrevPageLink CurrentPageReport NextPageLink',
              default:
                'FirstPageLink PrevPageLink PageLinks NextPageLink LastPageLink CurrentPageReport',
            }"
            current-page-report-template="第 {currentPage} / {totalPages} 页"
            aria-label="排行榜分页"
            @page="goToPage($event.page + 1)"
          />
        </div>
      </div>

      <!-- Right 3 cols: Contextual Sidebar -->
      <aside class="flex min-w-0 flex-col gap-4 lg:sticky lg:top-24 lg:col-span-3">
        <!-- My Rank Card -->
        <Card v-if="currentUserId !== null" :pt="sideCardPt" aria-label="我的排名">
          <template #content>
            <div class="mb-3 flex items-center justify-between gap-2">
              <h2 class="text-sm font-semibold text-color">我的排名</h2>
              <Tag
                v-if="mySummary"
                severity="success"
                :value="mySummary.nickname"
                class="max-w-[9rem] truncate !text-xs"
              />
            </div>

            <div v-if="myProfileLoading && !mySummary" class="space-y-3">
              <Skeleton width="5rem" height="2rem" />
              <Skeleton height="0.5rem" />
              <Skeleton height="2.5rem" />
            </div>

            <template v-else-if="mySummary">
              <div class="mb-2.5 flex items-baseline justify-between gap-2">
                <p
                  class="text-3xl font-bold tracking-tight text-emerald-600 tabular-nums dark:text-emerald-400"
                >
                  {{ mySummary.rank != null ? `#${mySummary.rank}` : '未上榜' }}
                </p>
                <Tag
                  v-if="myPercentile"
                  severity="secondary"
                  :value="`前 ${myPercentile}%`"
                  class="!text-xs tabular-nums"
                />
              </div>

              <ProgressBar
                :value="myAcRate"
                :show-value="false"
                aria-hidden="true"
                class="!h-1.5"
              />

              <dl
                class="my-3.5 grid grid-cols-3 gap-2 border-y border-surface-200/80 py-3 text-xs dark:border-surface-800"
              >
                <div>
                  <dt class="text-muted-color">已解决</dt>
                  <dd
                    class="mt-0.5 text-sm font-bold text-emerald-600 tabular-nums dark:text-emerald-400"
                  >
                    {{ mySummary.solved_count.toLocaleString('zh-CN') }}
                  </dd>
                </div>
                <div>
                  <dt class="text-muted-color">通过率</dt>
                  <dd class="mt-0.5 text-sm font-semibold text-color tabular-nums">
                    {{ myAcRate.toFixed(1) }}%
                  </dd>
                </div>
                <div>
                  <dt class="text-muted-color">总提交</dt>
                  <dd class="mt-0.5 text-sm font-semibold text-color tabular-nums">
                    {{ mySummary.submission_count.toLocaleString('zh-CN') }}
                  </dd>
                </div>
              </dl>

              <div class="grid gap-2" :class="myRankPage !== null ? 'grid-cols-2' : 'grid-cols-1'">
                <Button
                  v-if="myRankPage !== null"
                  label="定位我"
                  icon="pi pi-map-marker"
                  size="small"
                  severity="primary"
                  outlined
                  @click="locateMe"
                />
                <Button
                  label="个人主页"
                  icon="pi pi-user"
                  size="small"
                  severity="secondary"
                  outlined
                  @click="openMyProfile"
                />
              </div>
            </template>

            <p v-else class="text-xs text-muted-color">暂无个人排名统计</p>
          </template>
        </Card>

        <!-- Page Overview & Rules Card -->
        <Card :pt="sideCardPt" aria-label="本页概况与排序规则">
          <template #content>
            <div class="mb-3 flex items-center justify-between gap-2">
              <h2 class="text-sm font-semibold text-color">本页概况与规则</h2>
              <i class="pi pi-info-circle text-xs text-muted-color" aria-hidden="true" />
            </div>

            <dl class="space-y-2 text-xs">
              <div class="flex items-center justify-between gap-2">
                <dt class="text-muted-color">本页最高解题</dt>
                <dd class="font-semibold text-color tabular-nums">
                  {{ pageTopSolved !== null ? `${pageTopSolved.toLocaleString('zh-CN')} 题` : '—' }}
                </dd>
              </div>
              <div class="flex items-center justify-between gap-2">
                <dt class="text-muted-color">本页平均通过率</dt>
                <dd class="font-semibold text-color tabular-nums">
                  {{ pageAvgRate !== null ? `${pageAvgRate}%` : '—' }}
                </dd>
              </div>
              <div class="flex items-center justify-between gap-2">
                <dt class="text-muted-color">当前展示范围</dt>
                <dd class="font-semibold text-color tabular-nums">{{ rangeLabel }}</dd>
              </div>
            </dl>

            <div
              class="mt-3.5 space-y-2 border-t border-surface-200/80 pt-3.5 text-xs dark:border-surface-800"
            >
              <p class="font-medium text-muted-color">排名优先级</p>
              <ol class="space-y-1.5 text-color">
                <li class="flex items-center justify-between gap-2">
                  <span>1. 已解决题数</span>
                  <Tag severity="secondary" value="降序" class="!text-[11px]" />
                </li>
                <li class="flex items-center justify-between gap-2">
                  <span>2. 总提交次数</span>
                  <Tag severity="secondary" value="升序" class="!text-[11px]" />
                </li>
                <li class="flex items-center justify-between gap-2">
                  <span>3. 最近解题时间</span>
                  <Tag severity="secondary" value="先达优先" class="!text-[11px]" />
                </li>
              </ol>
              <p class="pt-1 text-[11px] text-muted-color">仅展示公开昵称与解题统计数据。</p>
            </div>
          </template>
        </Card>
      </aside>
    </div>
  </section>
</template>
