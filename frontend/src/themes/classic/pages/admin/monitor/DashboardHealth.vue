<script setup lang="ts">
import { computed } from 'vue';
import Card from 'primevue/card';
import Tag from 'primevue/tag';
import type { SystemHealth } from '@/features/admin/monitorApi';
import { monitorHealth } from '@/features/admin/monitorHealth';
import type { MonitorPanelState } from '@/features/admin/monitorResource';
import MonitorStatus from './MonitorStatus.vue';

const { system, state } = defineProps<{ system?: SystemHealth; state: MonitorPanelState }>();
defineEmits<{ retry: [] }>();
const services = computed(() => (system ? monitorHealth(system) : []));
</script>

<template>
  <Card class="min-w-0">
    <template #title><h2 class="text-lg">系统健康</h2></template>
    <template #content>
      <MonitorStatus :state="state" label="系统健康" @retry="$emit('retry')" />
      <div class="grid min-w-0 gap-2 md:grid-cols-2 xl:grid-cols-3">
        <section
          v-for="(service, index) in services"
          :key="`${service.name}-${index}`"
          :aria-label="service.name"
          class="min-w-0 rounded-lg border border-surface-200 p-3 dark:border-surface-700"
        >
          <div class="flex flex-wrap items-start justify-between gap-1">
            <h3 class="min-w-0 break-words text-sm font-semibold">{{ service.name }}</h3>
            <Tag
              :value="service.status"
              :severity="service.severity"
              class="max-w-full whitespace-normal !text-xs"
            />
          </div>
          <dl v-if="service.metrics.length" class="mt-2 space-y-1 text-sm">
            <div
              v-for="[label, value] in service.metrics"
              :key="label"
              class="flex flex-wrap justify-between gap-x-2"
            >
              <dt class="text-muted-color">{{ label }}</dt>
              <dd class="break-words tabular-nums">{{ value }}</dd>
            </div>
          </dl>
          <p v-if="service.note" class="mt-2 break-words text-xs text-muted-color">
            {{ service.note }}
          </p>
          <details v-if="service.details" class="mt-2 text-sm">
            <summary class="w-fit cursor-pointer text-primary">
              查看详情<span class="sr-only">：{{ service.name }}</span>
            </summary>
            <dl class="mt-2 space-y-1">
              <div
                v-for="[label, value] in service.details"
                :key="label"
                class="flex flex-wrap justify-between gap-x-2 break-words"
              >
                <dt class="text-muted-color">{{ label }}</dt>
                <dd class="tabular-nums">{{ value }}</dd>
              </div>
            </dl>
          </details>
        </section>
      </div>
    </template>
  </Card>
</template>
