<script setup lang="ts">
import Button from 'primevue/button';
import IconField from 'primevue/iconfield';
import InputIcon from 'primevue/inputicon';
import InputText from 'primevue/inputtext';
import ToggleSwitch from 'primevue/toggleswitch';
import type { RankExportKind } from './rankExport';
import type { PenaltyUnit, RankFilterCounts, RankRefreshSnapshot, RowFilter } from './rankingModel';
import RankingRefreshControls from './RankingRefreshControls.vue';

defineProps<{
  contestId: number;
  refreshSnapshot?: RankRefreshSnapshot;
  loading: boolean;
  hasSelfRank: boolean;
  canManage: boolean;
  filterCounts: RankFilterCounts;
}>();

const searchQuery = defineModel<string>('searchQuery', { required: true });
const rowFilter = defineModel<RowFilter>('rowFilter', { required: true });
const showUsername = defineModel<boolean>('showUsername', { required: true });
const penaltyUnit = defineModel<PenaltyUnit>('penaltyUnit', { required: true });

const emit = defineEmits<{
  reload: [];
  locate: [];
  export: [kind: RankExportKind];
}>();
</script>

<template>
  <div class="flex flex-col gap-3">
    <div class="flex flex-wrap items-center justify-between gap-2.5">
      <div class="flex flex-wrap items-center gap-2.5">
        <span class="text-lg font-bold text-color">排行榜</span>
        <RankingRefreshControls
          :contest-id="contestId"
          :refresh-snapshot="refreshSnapshot"
          :loading="loading"
          @reload="emit('reload')"
        />
        <label
          for="contest-rank-show-username"
          class="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-surface-200 bg-surface-50 px-2 py-0.5 text-xs text-color dark:border-surface-700 dark:bg-surface-800/70"
          title="控制排行榜是否显示用户名列（默认隐藏）"
        >
          <ToggleSwitch v-model="showUsername" input-id="contest-rank-show-username" />
          <span>显示用户名</span>
        </label>
        <div
          class="inline-flex items-center gap-1 rounded-lg border border-surface-200 bg-surface-50 px-2 py-0.5 text-xs text-color dark:border-surface-700 dark:bg-surface-800/70"
          role="group"
          aria-label="总时间显示格式"
        >
          <span class="text-muted-color">总时间</span>
          <Button
            size="small"
            label="分"
            class="!px-2 !py-0.5 !text-xs"
            :severity="penaltyUnit === 'minutes' ? 'primary' : 'secondary'"
            :text="penaltyUnit !== 'minutes'"
            @click="penaltyUnit = 'minutes'"
          />
          <Button
            size="small"
            label="时:分"
            class="!px-2 !py-0.5 !text-xs"
            :severity="penaltyUnit === 'hhmm' ? 'primary' : 'secondary'"
            :text="penaltyUnit !== 'hhmm'"
            @click="penaltyUnit = 'hhmm'"
          />
        </div>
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

    <div class="flex flex-wrap items-center justify-between gap-2">
      <div class="flex flex-wrap items-center gap-2">
        <IconField>
          <InputIcon class="pi pi-search" />
          <InputText
            v-model="searchQuery"
            size="small"
            placeholder="搜索用户名或姓名..."
            aria-label="搜索用户名或姓名"
            class="w-52 max-w-full"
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
        列头为全榜 AC / 计分尝试人数 · 右侧题目区支持鼠标拖动横滚
      </span>
    </div>
  </div>
</template>
