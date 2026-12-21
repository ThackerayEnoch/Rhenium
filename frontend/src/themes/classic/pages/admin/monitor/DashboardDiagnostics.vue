<script setup lang="ts">
import Button from 'primevue/button';
import Dialog from 'primevue/dialog';
import Tag from 'primevue/tag';
import { useToast } from 'primevue/usetoast';
import type { ErrorDetail, StuckSubmission } from '@/features/admin/monitorApi';
import { duration, timeLabel, unavailable } from '@/features/admin/monitorPresentation';
import type { MonitorPanelState } from '@/features/admin/monitorResource';
import { statusMap } from '../../submissions/presentation';
import MonitorStatus from './MonitorStatus.vue';

const { selection, state, entries, error } = defineProps<{
  selection?: 'stuck' | number;
  state: MonitorPanelState;
  entries?: StuckSubmission[];
  error?: ErrorDetail;
}>();
defineEmits<{ close: []; retry: [] }>();
const toast = useToast();

async function copyDetail() {
  if (!error) return;
  try {
    await navigator.clipboard.writeText(error.detail ?? error.message);
    toast.add({ severity: 'success', summary: '已复制到剪贴板', life: 3000 });
  } catch {
    toast.add({ severity: 'error', summary: '复制失败', life: 3000 });
  }
}
</script>

<template>
  <Dialog
    id="monitor-diagnostic"
    :visible="selection !== undefined"
    :header="selection === 'stuck' ? '卡住提交' : '错误详情'"
    :draggable="false"
    modal
    class="max-w-[calc(100vw-2rem)]"
    :style="{ width: '42rem' }"
    :close-button-props="{ 'aria-label': '关闭' }"
    @update:visible="
      (visible) => {
        if (!visible) $emit('close');
      }
    "
  >
    <MonitorStatus
      :state="state"
      :label="selection === 'stuck' ? '卡住提交' : '错误详情'"
      @retry="$emit('retry')"
    />
    <template v-if="selection === 'stuck'">
      <p class="mb-3 text-sm text-muted-color">
        中间状态超过 300 秒。按最早更新时间检查前 50 条候选，过滤后可能更少。详情和汇总独立采样。
      </p>
      <p v-if="entries && !entries.length">暂无卡住提交</p>
      <ul
        v-else-if="entries?.length"
        class="divide-y divide-surface-200 dark:divide-surface-700"
        aria-label="只读提交列表"
      >
        <li v-for="item in entries" :key="item.id" class="break-words py-3">
          <p class="font-medium">
            提交 #{{ item.id }} · {{ statusMap[item.status] ?? unavailable }} ·
            {{ duration(item.stuck_secs) }}
          </p>
          <p class="text-sm text-muted-color">
            题目 {{ item.problem_display_id ?? item.problem_id }} ·
            {{ item.username ?? `用户 #${item.user_id}` }}
            <template v-if="item.contest_id != null"> · 比赛 #{{ item.contest_id }}</template>
            · {{ item.language_name ?? unavailable }}
          </p>
          <p class="text-sm">最后更新 {{ timeLabel(item.updated_at) }}</p>
        </li>
      </ul>
    </template>
    <div v-else-if="error" class="space-y-3 break-words">
      <div class="flex flex-wrap items-center gap-2">
        <Tag
          :value="error.is_resolved ? '已解决' : '未解决'"
          :severity="error.is_resolved ? 'success' : 'warn'"
        />
        <p>{{ error.service }} · {{ error.level }} · {{ timeLabel(error.created_at) }}</p>
      </div>
      <p>{{ error.message }}</p>
      <p v-if="error.error_code || error.trace_id" class="text-sm text-muted-color">
        <span v-if="error.error_code">错误码 {{ error.error_code }}</span>
        <span v-if="error.trace_id" class="ml-2">Trace ID {{ error.trace_id }}</span>
      </p>
      <pre
        class="whitespace-pre-wrap break-words rounded bg-surface-100 p-3 text-xs dark:bg-surface-800">{{ error.detail ?? error.message }}<template v-if="error.context != null">
{{ JSON.stringify(error.context, null, 2) }}</template></pre>
      <Button label="复制详情" severity="secondary" size="small" @click="copyDetail" />
    </div>
  </Dialog>
</template>
