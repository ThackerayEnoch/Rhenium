<script setup lang="ts">
import Button from 'primevue/button';
import Dialog from 'primevue/dialog';
import Tag from 'primevue/tag';
import { useNotify } from '@/shared/notify';
import type { ErrorDetail, StuckSubmission } from '@/features/admin/monitorApi';
import { duration, timeLabel, unavailable } from '@/features/admin/monitorPresentation';
import type { MonitorPanelState } from '@/features/admin/monitorResource';
import { statusMap } from '../../submissions/presentation';
import MonitorStatus from './MonitorStatus.vue';

const { selection, state, entries, error, canManage, resolving } = defineProps<{
  selection?: 'stuck' | number;
  state: MonitorPanelState;
  entries?: StuckSubmission[];
  error?: ErrorDetail;
  canManage?: boolean;
  resolving?: boolean;
}>();
defineEmits<{ close: []; retry: []; resolveError: [id: number, isResolved: boolean] }>();
const notify = useNotify();

async function copyDetail() {
  if (!error) return;
  try {
    await navigator.clipboard.writeText(error.detail ?? error.message);
    notify.success('已复制到剪贴板');
  } catch {
    notify.error('复制失败');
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
    :style="{ width: '44rem' }"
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
      <p class="mb-3 text-xs text-muted-color">
        中间状态超过 300 秒。按最早更新时间检查前 50 条候选，过滤后可能更少。详情和汇总独立采样。
      </p>
      <div
        v-if="entries && !entries.length"
        class="rounded-xl border border-dashed border-surface-200 py-8 text-center text-sm text-muted-color dark:border-surface-800"
      >
        暂无卡住提交
      </div>
      <ul
        v-else-if="entries?.length"
        class="max-h-[60vh] space-y-2.5 overflow-y-auto pr-1"
        aria-label="只读提交列表"
      >
        <li
          v-for="item in entries"
          :key="item.id"
          class="break-words rounded-xl border border-surface-200/90 bg-surface-50/70 p-3 dark:border-surface-800 dark:bg-surface-800/40"
        >
          <div class="flex flex-wrap items-center justify-between gap-2">
            <p class="text-sm font-semibold text-color">
              提交 #{{ item.id }} · {{ statusMap[item.status] ?? unavailable }}
            </p>
            <Tag
              severity="warn"
              :value="`卡住 ${duration(item.stuck_secs)}`"
              class="!text-xs tabular-nums"
            />
          </div>
          <p class="mt-1.5 text-xs text-muted-color">
            题目 {{ item.problem_display_id ?? item.problem_id }} ·
            {{ item.username ?? `用户 #${item.user_id}` }}
            <template v-if="item.contest_id != null"> · 比赛 #{{ item.contest_id }}</template>
            · {{ item.language_name ?? unavailable }}
          </p>
          <p class="mt-1 text-xs text-muted-color tabular-nums">
            最后更新 {{ timeLabel(item.updated_at) }}
          </p>
        </li>
      </ul>
    </template>
    <div v-else-if="error" class="space-y-3 break-words">
      <div class="flex flex-wrap items-center gap-2 text-xs">
        <Tag
          :value="error.is_resolved ? '已解决' : '未解决'"
          :severity="error.is_resolved ? 'success' : 'warn'"
          class="!text-xs"
        />
        <span class="font-medium text-color">{{ error.service }}</span>
        <span class="text-muted-color">{{ error.level }}</span>
        <span class="text-muted-color tabular-nums">{{ timeLabel(error.created_at) }}</span>
      </div>
      <p class="text-sm font-medium text-color">{{ error.message }}</p>
      <div
        v-if="error.error_code || error.trace_id"
        class="flex flex-wrap items-center gap-2 text-xs text-muted-color"
      >
        <Tag v-if="error.error_code" severity="secondary" :value="`错误码 ${error.error_code}`" />
        <Tag v-if="error.trace_id" severity="secondary" :value="`Trace ID ${error.trace_id}`" />
      </div>
      <pre
        class="max-h-80 overflow-auto whitespace-pre-wrap break-words rounded-lg border border-surface-200 bg-surface-50 p-3 font-mono text-xs text-color dark:border-surface-800 dark:bg-surface-950">{{ error.detail ?? error.message }}<template v-if="error.context != null">
{{ JSON.stringify(error.context, null, 2) }}</template></pre>
      <div class="flex flex-wrap justify-end gap-2">
        <Button
          v-if="canManage"
          type="button"
          :label="error.is_resolved ? '标为未解决' : '标记已解决'"
          :icon="error.is_resolved ? 'pi pi-replay' : 'pi pi-check'"
          :aria-label="
            error.is_resolved
              ? `详情中标记错误 ${error.id} 为未解决`
              : `详情中标记错误 ${error.id} 为已解决`
          "
          :severity="error.is_resolved ? 'secondary' : 'success'"
          outlined
          size="small"
          :loading="!!resolving"
          :disabled="!!resolving"
          @click="$emit('resolveError', error.id, !error.is_resolved)"
        />
        <Button
          label="复制详情"
          icon="pi pi-copy"
          severity="secondary"
          outlined
          size="small"
          @click="copyDetail"
        />
      </div>
    </div>
  </Dialog>
</template>
