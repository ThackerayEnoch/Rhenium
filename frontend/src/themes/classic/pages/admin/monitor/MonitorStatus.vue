<script setup lang="ts">
import Button from 'primevue/button';
import type { MonitorPanelState } from '@/features/admin/monitorResource';

defineProps<{ state: MonitorPanelState; label: string }>();
defineEmits<{ retry: [] }>();
</script>

<template>
  <div
    v-if="(state.loading && state.receivedAt === undefined) || state.stale || state.error"
    class="mb-3 space-y-2 text-xs"
  >
    <p
      v-if="state.loading && state.receivedAt === undefined && !state.error"
      role="status"
      class="flex items-center gap-2 text-muted-color"
    >
      <i class="pi pi-spin pi-spinner" aria-hidden="true" />
      <span>正在加载{{ label }}…</span>
    </p>
    <div
      v-if="state.stale || state.error"
      role="alert"
      class="flex flex-wrap items-center justify-between gap-2 rounded-lg border px-3 py-2"
      :class="
        state.error
          ? 'border-red-200 bg-red-50/70 text-red-700 dark:border-red-900/60 dark:bg-red-950/40 dark:text-red-300'
          : 'border-amber-200 bg-amber-50/70 text-amber-800 dark:border-amber-900/60 dark:bg-amber-950/40 dark:text-amber-300'
      "
    >
      <div class="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
        <i
          class="pi shrink-0"
          :class="state.error ? 'pi-exclamation-circle' : 'pi-clock'"
          aria-hidden="true"
        />
        <span v-if="state.stale" class="font-medium">数据已陈旧</span>
        <span v-if="state.error" class="break-words">{{ state.error }}</span>
      </div>
      <Button
        v-if="state.error"
        :label="`重试${label}`"
        icon="pi pi-refresh"
        size="small"
        severity="secondary"
        outlined
        class="!px-2 !py-1 !text-xs"
        :disabled="state.loading"
        @click="$emit('retry')"
      />
    </div>
  </div>
</template>
