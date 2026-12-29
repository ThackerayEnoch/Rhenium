<script setup lang="ts">
import Button from 'primevue/button';
import IconField from 'primevue/iconfield';
import InputIcon from 'primevue/inputicon';
import InputText from 'primevue/inputtext';
import ToggleSwitch from 'primevue/toggleswitch';
import type { RankExportKind } from './rankExport';
import type { RankFilterCounts, RowFilter } from './rankingModel';

defineProps<{
  remainingSeconds: number;
  updatedAtLabel: string;
  cachedAt?: string;
  loading: boolean;
  hasSelfRank: boolean;
  canManage: boolean;
  filterCounts: RankFilterCounts;
}>();

const searchQuery = defineModel<string>('searchQuery', { required: true });
const rowFilter = defineModel<RowFilter>('rowFilter', { required: true });
const autoRefresh = defineModel<boolean>('autoRefresh', { required: true });

const emit = defineEmits<{
  reload: [];
  locate: [];
  export: [kind: RankExportKind];
}>();
</script>

<template>
  <div class="flex flex-col gap-3">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="flex flex-wrap items-center gap-2.5">
        <span class="text-lg font-bold text-color">排行榜</span>
        <span
          v-if="remainingSeconds > 0"
          class="rounded-full border border-surface-200 bg-surface-100 px-3 py-1 text-xs font-medium text-muted-color dark:border-surface-700 dark:bg-surface-800"
        >
          数据更新倒计时: {{ remainingSeconds }}秒
        </span>
        <span
          v-else
          class="rounded-full border border-emerald-200 bg-emerald-50 px-3 py-1 text-xs font-medium text-emerald-700 dark:border-emerald-800 dark:bg-emerald-950/50 dark:text-emerald-300"
        >
          可获取最新数据
        </span>
        <span
          v-if="updatedAtLabel"
          class="text-xs text-muted-color"
          :title="cachedAt ? `缓存时间：${cachedAt}` : undefined"
        >
          上次更新: {{ updatedAtLabel }}
        </span>
        <Button
          label="刷新"
          icon="pi pi-refresh"
          size="small"
          :disabled="loading || remainingSeconds > 0"
          severity="secondary"
          outlined
          @click="emit('reload')"
        />
        <label
          for="contest-rank-auto-refresh"
          class="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-surface-200 bg-surface-50 px-2.5 py-1 text-xs text-color dark:border-surface-700 dark:bg-surface-800/70"
          title="倒计时归零后自动刷新一次（默认关闭，切换比赛时自动重置）"
        >
          <ToggleSwitch v-model="autoRefresh" input-id="contest-rank-auto-refresh" />
          <span>自动刷新</span>
        </label>
        <Button
          label="定位到我"
          icon="pi pi-map-marker"
          size="small"
          :disabled="!hasSelfRank"
          severity="info"
          outlined
          @click="emit('locate')"
        />
      </div>

      <div v-if="canManage" class="ml-auto flex flex-wrap justify-end gap-1.5">
        <Button
          label="导出已做名单"
          icon="pi pi-download"
          size="small"
          severity="secondary"
          outlined
          @click="emit('export', 'solved')"
        />
        <Button
          label="导出未做名单"
          icon="pi pi-download"
          size="small"
          severity="secondary"
          outlined
          @click="emit('export', 'unsolved')"
        />
        <Button
          label="导出全部名单"
          icon="pi pi-download"
          size="small"
          severity="secondary"
          outlined
          @click="emit('export', 'all')"
        />
      </div>
    </div>

    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="flex flex-wrap items-center gap-2">
        <IconField>
          <InputIcon class="pi pi-search" />
          <InputText
            v-model="searchQuery"
            size="small"
            placeholder="搜索用户名或姓名..."
            aria-label="搜索用户名或姓名"
            class="w-56 max-w-full"
          />
        </IconField>
        <div class="flex flex-wrap items-center gap-1.5" role="group" aria-label="状态筛选">
          <Button
            size="small"
            :label="`全部 (${filterCounts.all})`"
            :severity="rowFilter === 'all' ? 'primary' : 'secondary'"
            :outlined="rowFilter !== 'all'"
            @click="rowFilter = 'all'"
          />
          <Button
            size="small"
            :label="`仅看有 AC (${filterCounts.solved})`"
            :severity="rowFilter === 'solved' ? 'primary' : 'secondary'"
            :outlined="rowFilter !== 'solved'"
            @click="rowFilter = 'solved'"
          />
          <Button
            size="small"
            :label="`仅看有计分记录 (${filterCounts.scored})`"
            :severity="rowFilter === 'scored' ? 'primary' : 'secondary'"
            :outlined="rowFilter !== 'scored'"
            title="仅统计已 AC 或有计罚错误的选手，不含仅编译错误或未提交者"
            @click="rowFilter = 'scored'"
          />
        </div>
      </div>
      <span class="text-xs text-muted-color">
        列头数字为全榜 AC / 计分尝试人数（仅统计 AC 或有计罚错误）
      </span>
    </div>
  </div>
</template>
