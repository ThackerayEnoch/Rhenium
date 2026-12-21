<script setup lang="ts">
import Button from 'primevue/button';
import Card from 'primevue/card';
import Tag from 'primevue/tag';
import Timeline from 'primevue/timeline';
import type { ErrorSummary, OperationLog } from '@/features/admin/monitorApi';
import { timeLabel } from '@/features/admin/monitorPresentation';
import type { MonitorPanelState } from '@/features/admin/monitorResource';
import MonitorStatus from './MonitorStatus.vue';

defineProps<{
  errors?: ErrorSummary[];
  operations?: OperationLog[];
  errorState: MonitorPanelState;
  operationState: MonitorPanelState;
  diagnostic?: 'stuck' | number;
}>();
defineEmits<{ error: [id: number]; retryErrors: []; retryOperations: [] }>();
</script>

<template>
  <div class="grid min-w-0 items-start gap-4 lg:grid-cols-2">
    <Card id="monitor-errors" class="min-w-0" tabindex="-1">
      <template #title><h2 class="text-lg">最近错误</h2></template>
      <template #content>
        <MonitorStatus :state="errorState" label="最近错误" @retry="$emit('retryErrors')" />
        <p v-if="errors && !errors.length" class="text-sm text-muted-color">暂无错误记录</p>
        <ul v-else-if="errors?.length" class="divide-y divide-surface-200 dark:divide-surface-700">
          <li v-for="item in errors" :key="item.id" class="py-3 first:pt-0">
            <div class="flex flex-wrap items-center gap-2 text-sm">
              <Tag
                :value="item.is_resolved ? '已解决' : '未解决'"
                :severity="item.is_resolved ? 'success' : 'warn'"
              />
              <span class="break-words">{{ item.service }} · {{ item.level }}</span>
            </div>
            <p class="mt-1 break-words">{{ item.message }}</p>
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
      </template>
    </Card>
    <Card class="min-w-0">
      <template #title><h2 class="text-lg">最近操作</h2></template>
      <template #content>
        <MonitorStatus :state="operationState" label="最近操作" @retry="$emit('retryOperations')" />
        <p v-if="operations && !operations.length" class="text-sm text-muted-color">暂无操作记录</p>
        <Timeline
          v-else-if="operations?.length"
          :value="operations"
          :pt="{ eventOpposite: { class: '!hidden' }, eventContent: { class: 'min-w-0' } }"
        >
          <template #content="{ item }">
            <div class="min-w-0 space-y-1 break-words pb-4">
              <p class="font-medium">{{ item.summary ?? item.op_type }}</p>
              <p class="text-sm text-muted-color">
                {{ item.op_type }} · {{ item.username ?? `用户 #${item.user_id}` }} ·
                {{ item.is_success ? '成功' : '失败' }}
              </p>
              <time :datetime="item.created_at" class="block text-xs text-muted-color">{{
                timeLabel(item.created_at)
              }}</time>
            </div>
          </template>
        </Timeline>
      </template>
    </Card>
  </div>
</template>
