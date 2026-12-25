<script setup lang="ts">
import { computed, ref } from 'vue';
import Button from 'primevue/button';
import Card from 'primevue/card';
import Tag from 'primevue/tag';
import type { SystemHealth } from '@/features/admin/monitorApi';
import { monitorHealth } from '@/features/admin/monitorHealth';
import type { MonitorPanelState } from '@/features/admin/monitorResource';
import MonitorStatus from './MonitorStatus.vue';

const { system, state } = defineProps<{ system?: SystemHealth; state: MonitorPanelState }>();
defineEmits<{ retry: [] }>();

const cardPt = {
  root: {
    class:
      'min-w-0 !rounded-xl !border !border-surface-200 dark:!border-surface-800 !shadow-sm flex flex-col',
  },
  body: { class: '!p-4 sm:!p-5 flex-1 flex flex-col gap-3' },
  content: { class: '!p-0 flex-1 flex flex-col' },
};

const accents = {
  success: {
    dot: 'bg-emerald-500 dark:bg-emerald-400',
    accent: '',
    note: 'text-muted-color',
  },
  danger: {
    dot: 'bg-red-500 dark:bg-red-400',
    accent: 'border-l-[3px] border-l-red-500 dark:border-l-red-400',
    note: 'text-red-600 dark:text-red-400',
  },
  warn: {
    dot: 'bg-amber-500 dark:bg-amber-400',
    accent: 'border-l-[3px] border-l-amber-500 dark:border-l-amber-400',
    note: 'text-amber-700 dark:text-amber-300',
  },
  secondary: {
    dot: 'bg-surface-400 dark:bg-surface-500',
    accent: '',
    note: 'text-muted-color',
  },
  info: {
    dot: 'bg-blue-500 dark:bg-blue-400',
    accent: '',
    note: 'text-muted-color',
  },
};

const services = computed(() => (system ? monitorHealth(system) : []));
const healthyCount = computed(
  () => services.value.filter((s) => s.severity === 'success' || s.severity === 'info').length,
);
const faultCount = computed(
  () => services.value.filter((s) => s.severity === 'danger' || s.severity === 'warn').length,
);

const expandedKeys = ref<Record<string, boolean>>({});
function toggleDetail(key: string) {
  expandedKeys.value[key] = !expandedKeys.value[key];
}
</script>

<template>
  <Card :pt="cardPt">
    <template #content>
      <div class="mb-3 flex flex-wrap items-start justify-between gap-2">
        <div class="min-w-0">
          <h2 class="text-base font-semibold text-color">系统健康</h2>
          <p class="mt-0.5 text-xs text-muted-color">核心组件实时探测状态 · 异常节点自动高亮</p>
        </div>
        <div v-if="services.length" class="flex flex-wrap items-center gap-1.5">
          <Tag
            v-if="healthyCount > 0"
            severity="success"
            :value="`${healthyCount} 正常`"
            class="!text-xs tabular-nums"
          />
          <Tag
            v-if="faultCount > 0"
            severity="danger"
            :value="`${faultCount} 异常`"
            class="!text-xs tabular-nums"
          />
        </div>
      </div>

      <MonitorStatus :state="state" label="系统健康" @retry="$emit('retry')" />

      <div class="grid min-w-0 gap-3 sm:grid-cols-2 2xl:grid-cols-3">
        <section
          v-for="(service, index) in services"
          :key="`${service.name}-${index}`"
          :aria-label="service.name"
          class="flex min-w-0 flex-col rounded-xl border border-surface-200/90 bg-surface-50/70 p-3.5 transition-colors hover:border-surface-300 dark:border-surface-800 dark:bg-surface-800/40 dark:hover:border-surface-700"
          :class="accents[service.severity].accent"
        >
          <div class="flex flex-wrap items-center justify-between gap-1.5">
            <h3
              class="flex min-w-0 items-center gap-2 break-words text-sm font-semibold text-color"
            >
              <span
                class="h-2 w-2 shrink-0 rounded-full"
                :class="accents[service.severity].dot"
                aria-hidden="true"
              />
              {{ service.name }}
            </h3>
            <Tag
              :value="service.status"
              :severity="service.severity"
              class="max-w-full whitespace-normal !text-xs"
            />
          </div>

          <dl v-if="service.metrics.length" class="mt-2.5 space-y-1.5 text-xs">
            <div
              v-for="[label, value] in service.metrics"
              :key="label"
              class="flex flex-wrap justify-between gap-x-2"
            >
              <dt class="text-muted-color">{{ label }}</dt>
              <dd class="break-words font-medium text-color tabular-nums">{{ value }}</dd>
            </div>
          </dl>

          <p
            v-if="service.note"
            class="mt-2 break-words text-xs"
            :class="accents[service.severity].note"
          >
            {{ service.note }}
          </p>

          <div v-if="service.details" class="mt-auto pt-2.5">
            <Button
              type="button"
              text
              size="small"
              severity="primary"
              :icon="
                expandedKeys[`${service.name}-${index}`]
                  ? 'pi pi-chevron-down'
                  : 'pi pi-chevron-right'
              "
              :label="expandedKeys[`${service.name}-${index}`] ? '收起详情' : '查看详情'"
              :aria-label="`${expandedKeys[`${service.name}-${index}`] ? '收起详情' : '查看详情'}：${service.name}`"
              :aria-expanded="!!expandedKeys[`${service.name}-${index}`]"
              class="!px-1.5 !py-1 !text-xs font-medium whitespace-nowrap"
              @click="toggleDetail(`${service.name}-${index}`)"
            />
            <dl
              v-if="expandedKeys[`${service.name}-${index}`]"
              class="mt-2 space-y-1 border-t border-dashed border-surface-200 pt-2 text-xs dark:border-surface-700"
            >
              <div
                v-for="[label, value] in service.details"
                :key="label"
                class="flex flex-wrap justify-between gap-x-2 break-words"
              >
                <dt class="text-muted-color">{{ label }}</dt>
                <dd class="font-medium text-color tabular-nums">{{ value }}</dd>
              </div>
            </dl>
          </div>
        </section>
      </div>
    </template>
  </Card>
</template>
