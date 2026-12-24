<script setup lang="ts">
import Button from 'primevue/button';
import type { MonitorPanelState } from '@/features/admin/monitorResource';

defineProps<{ state: MonitorPanelState; label: string }>();
defineEmits<{ retry: [] }>();
</script>

<template>
  <div
    v-if="(state.loading && state.receivedAt === undefined) || state.stale || state.error"
    class="mb-3 space-y-2 text-sm"
  >
    <p
      v-if="state.loading && state.receivedAt === undefined && !state.error"
      role="status"
      class="text-muted-color"
    >
      正在加载{{ label }}…
    </p>
    <p v-if="state.stale" role="status" class="text-orange-700 dark:text-orange-300">数据已陈旧</p>
    <div v-if="state.error" class="flex flex-wrap items-center gap-x-2 gap-y-1">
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
