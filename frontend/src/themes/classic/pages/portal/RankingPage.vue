<script setup lang="ts">
import Avatar from 'primevue/avatar';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import Paginator from 'primevue/paginator';
import ProgressBar from 'primevue/progressbar';
import Skeleton from 'primevue/skeleton';
import Tag from 'primevue/tag';
import { RouterLink } from 'vue-router';
import { safeAvatarUrl, type RankingPage } from '@/features/portal/api';
import { useRanking } from '@/features/portal/ranking';

const { rows, total, page, pageSize, loading, failed, loadRanking, goToPage } = useRanking();
const medalColors = [
  'bg-amber-100 text-amber-900 dark:bg-amber-900 dark:text-amber-100',
  'bg-slate-200 text-slate-800 dark:bg-slate-700 dark:text-slate-100',
  'bg-orange-100 text-orange-900 dark:bg-orange-900 dark:text-orange-100',
];
const dateFormat = new Intl.DateTimeFormat('zh-CN', { dateStyle: 'short', timeStyle: 'short' });

function acRate({ ac_count, submission_count }: RankingPage['items'][number]) {
  return submission_count > 0 ? Number(((ac_count / submission_count) * 100).toFixed(1)) : 0;
}
</script>

<template>
  <section
    class="overflow-hidden rounded-xl border border-surface bg-white shadow-sm dark:bg-gray-800"
    aria-labelledby="ranking-title"
    :aria-busy="loading"
  >
    <header class="flex flex-wrap items-center justify-between gap-3 border-b border-surface p-5">
      <h1 id="ranking-title" class="flex items-center gap-3 text-2xl font-bold text-surface-900">
        <i class="pi pi-chart-bar text-primary" aria-hidden="true" /> 用户排行榜
      </h1>
      <Tag v-if="!failed && (!loading || total > 0)" icon="pi pi-users" :value="`共 ${total} 人`" />
    </header>
    <DataTable
      :value="loading || failed ? [] : rows"
      data-key="id"
      striped-rows
      table-style="min-width: 49rem"
    >
      <Column header="排名">
        <template #body="{ data }">
          <Tag
            v-if="data.rank <= 3"
            icon="pi pi-trophy"
            :value="String(data.rank)"
            :class="medalColors[data.rank - 1]"
          />
          <span v-else class="font-semibold tabular-nums">{{ data.rank }}</span>
        </template>
      </Column>
      <Column header="用户">
        <template #body="{ data }">
          <RouterLink
            class="inline-flex items-center gap-3 rounded text-inherit hover:text-primary"
            :to="`/users/${data.id}`"
          >
            <Avatar
              :image="safeAvatarUrl(data.avatar_url) ?? undefined"
              :icon="safeAvatarUrl(data.avatar_url) ? undefined : 'pi pi-user'"
              shape="circle"
              aria-hidden="true"
              class="shrink-0"
              :pt="{ image: { alt: '', width: 32, height: 32 } }"
            />
            <span class="flex min-w-0 flex-col break-words">
              <strong>{{ data.nickname }}</strong>
              <small class="text-surface-500 dark:text-surface-400">@{{ data.username }}</small>
            </span>
          </RouterLink>
        </template>
      </Column>
      <Column field="solved_count" header="已解决" class="tabular-nums" />
      <Column field="submission_count" header="总提交" class="tabular-nums" />
      <Column field="ac_count" header="AC" class="tabular-nums" />
      <Column header="通过率">
        <template #body="{ data }">
          <div class="flex min-w-28 items-center gap-2">
            <ProgressBar
              :value="acRate(data)"
              :show-value="false"
              aria-label="通过率"
              class="h-2 flex-1"
            />
            <span class="text-sm tabular-nums">{{ acRate(data) }}%</span>
          </div>
        </template>
      </Column>
      <Column header="最近解题">
        <template #body="{ data }">
          <time
            v-if="data.last_solved_at"
            :datetime="data.last_solved_at"
            class="whitespace-nowrap"
          >
            {{ dateFormat.format(new Date(data.last_solved_at)) }}
          </time>
          <span v-else>—</span>
        </template>
      </Column>
      <template #empty>
        <div v-if="loading" class="grid gap-4 py-3" role="status" aria-label="加载排行榜">
          <Skeleton v-for="line in 5" :key="line" height="2rem" />
        </div>
        <div v-else-if="failed" class="py-6 text-center">
          <Button label="重试" icon="pi pi-refresh" severity="secondary" @click="loadRanking" />
        </div>
        <div v-else class="flex items-center justify-center gap-2 py-6 text-surface-500">
          <i class="pi pi-chart-bar" aria-hidden="true" />
          <span>暂无排行数据</span>
        </div>
      </template>
    </DataTable>
    <Paginator
      :first="(page - 1) * pageSize"
      :rows="pageSize"
      :total-records="total"
      :always-show="false"
      :template="{
        '640px': 'PrevPageLink CurrentPageReport NextPageLink',
        default: 'FirstPageLink PrevPageLink PageLinks NextPageLink LastPageLink CurrentPageReport',
      }"
      current-page-report-template="第 {currentPage} / {totalPages} 页"
      aria-label="排行榜分页"
      @page="goToPage($event.page + 1)"
    />
  </section>
</template>
