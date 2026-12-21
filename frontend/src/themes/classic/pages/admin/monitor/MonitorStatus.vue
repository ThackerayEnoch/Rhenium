<script setup lang="ts">
import Button from 'primevue/button';
import type { MonitorPanelState } from '@/features/admin/monitorResource';
import { timeLabel } from '@/features/admin/monitorPresentation';

defineProps<{ state: MonitorPanelState; label: string }>();
defineEmits<{ retry: [] }>();
</script>

<template>
  <div
    v-if="state.receivedAt !== undefined || state.error || state.loading"
    class="mb-3 space-y-2 text-sm"
  >
    <p v-if="state.receivedAt !== undefined" class="text-muted-color">
      上次收到
      <time :datetime="new Date(state.receivedAt).toISOString()">{{
        timeLabel(state.receivedAt)
      }}</time>
    </p>
    <p v-else-if="state.loading && !state.error" role="status" class="text-muted-color">
      正在加载{{ label }}…
    </p>
    <p
      v-if="state.stale && !state.error"
      role="status"
      class="text-orange-700 dark:text-orange-300"
    >
      数据已陈旧
    </p>
    <div v-if="state.error" class="flex flex-wrap items-center gap-x-2 gap-y-1">
      <p role="alert" class="text-red-700 dark:text-red-300">
        {{ state.stale ? '数据已陈旧。' : '' }}{{ state.error }}
      </p>
      <Button
        :label="`重试${label}`"
        size="small"
        severity="secondary"
        text
        :disabled="state.loading"
        @click="$emit('retry')"
      />
    </div>
  </div>
</template>
