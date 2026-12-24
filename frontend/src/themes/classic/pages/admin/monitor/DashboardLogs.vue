<script setup lang="ts">
import { computed } from 'vue';
import Button from 'primevue/button';
import Card from 'primevue/card';
import Tag from 'primevue/tag';
import Timeline from 'primevue/timeline';
import type { ErrorSummary, OperationLog } from '@/features/admin/monitorApi';
import { timeLabel } from '@/features/admin/monitorPresentation';
import type { MonitorPanelState } from '@/features/admin/monitorResource';
import MonitorStatus from './MonitorStatus.vue';

const { errors, operations } = defineProps<{
  errors?: ErrorSummary[];
  operations?: OperationLog[];
  errorState: MonitorPanelState;
  operationState: MonitorPanelState;
  diagnostic?: 'stuck' | number;
}>();
defineEmits<{ error: [id: number]; retryErrors: []; retryOperations: [] }>();
const recentErrors = computed(() => (errors ?? []).slice(0, 50));
const recentOperations = computed(() => (operations ?? []).slice(0, 50));

function operationSeverity(item: OperationLog) {
  if (!item.is_success) return 'danger';
  if (item.op_type.endsWith('.delete')) return 'warn';
  if (item.op_type.endsWith('.create')) return 'success';
  return 'info';
}
</script>

<template>
  <div class="grid min-w-0 items-stretch gap-4 lg:grid-cols-3">
    <Card id="monitor-errors" class="min-w-0 lg:col-span-2" tabindex="-1">
      <template #title>
        <div class="flex flex-wrap items-center justify-between gap-2">
          <h2 class="flex items-center gap-2 text-lg">
            <i class="pi pi-exclamation-triangle text-red-500" aria-hidden="true" /> 错误日志
          </h2>
          <Tag severity="danger" value="最近 50 条" />
        </div>
      </template>
      <template #content>
        <div
          class="h-[380px] overflow-y-auto pr-1"
          tabindex="0"
          role="region"
          aria-label="错误日志列表"
        >
          <MonitorStatus :state="errorState" label="最近错误" @retry="$emit('retryErrors')" />
          <p v-if="errors && !errors.length" class="text-sm text-muted-color">暂无错误记录</p>
          <ul
            v-else-if="recentErrors.length"
            class="divide-y divide-surface-200 dark:divide-surface-700"
          >
            <li
              v-for="item in recentErrors"
              :key="item.id"
              :data-error-id="item.id"
              class="py-2 first:pt-0"
            >
              <div class="flex flex-wrap items-center gap-2 text-sm">
                <Tag
                  :value="item.is_resolved ? '已解决' : '未解决'"
                  :severity="item.is_resolved ? 'success' : 'warn'"
                />
                <span class="break-words">{{ item.service }} · {{ item.level }}</span>
              </div>
              <p class="mt-1 truncate">{{ item.message }}</p>
              <div class="mt-1 flex flex-wrap items-center justify-between gap-1">
                <time :datetime="item.created_at" class="text-sm text-muted-color">{{
                  timeLabel(item.created_at)
                }}</time>
                <Button
                  label="查看详情"
                  :aria-label="`查看错误 ${item.id}`"
                  size="small"
                  severity="secondary"
                  text
                  aria-haspopup="dialog"
                  :aria-expanded="diagnostic === item.id"
                  :aria-controls="diagnostic === item.id ? 'monitor-diagnostic' : undefined"
                  @click="$emit('error', item.id)"
                />
              </div>
            </li>
          </ul>
        </div>
      </template>
    </Card>
    <Card class="min-w-0">
      <template #title>
        <div class="flex flex-wrap items-center justify-between gap-2">
          <h2 class="flex items-center gap-2 text-lg">
            <i class="pi pi-history text-sky-500" aria-hidden="true" /> 重要操作
          </h2>
          <Tag severity="info" value="最近 50 条" />
        </div>
      </template>
      <template #content>
        <div
          class="h-[380px] overflow-y-auto pr-1"
          tabindex="0"
          role="region"
          aria-label="重要操作列表"
        >
          <MonitorStatus
            :state="operationState"
            label="最近操作"
            @retry="$emit('retryOperations')"
          />
          <p v-if="operations && !operations.length" class="text-sm text-muted-color">
            暂无操作记录
          </p>
          <Timeline
            v-else-if="recentOperations.length"
            :value="recentOperations"
            :pt="{ eventOpposite: { class: '!hidden' }, eventContent: { class: 'min-w-0' } }"
          >
            <template #content="{ item }">
              <div class="min-w-0 space-y-1 break-words pb-4" :data-operation-id="item.id">
                <p class="font-medium">{{ item.summary ?? item.op_type }}</p>
                <div class="flex flex-wrap items-center gap-1 text-sm text-muted-color">
                  <Tag :value="item.op_type" :severity="operationSeverity(item)" />
                  <span
                    >{{ item.username ?? `用户 #${item.user_id}` }} ·
                    {{ item.is_success ? '成功' : '失败' }}</span
                  >
                </div>
                <time :datetime="item.created_at" class="block text-xs text-muted-color">{{
                  timeLabel(item.created_at)
                }}</time>
              </div>
            </template>
          </Timeline>
        </div>
      </template>
    </Card>
  </div>
</template>
