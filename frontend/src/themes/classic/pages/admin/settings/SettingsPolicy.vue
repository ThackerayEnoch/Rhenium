<script setup lang="ts">
import ToggleSwitch from 'primevue/toggleswitch';
import type { components } from '@/api/generated/schema';
import { featureFlags, registrationFlags } from '@/features/admin/systemSettings/values';

type Policy = components['schemas']['RegistrationPolicy'] | components['schemas']['FeaturePolicy'];
const { value } = defineProps<{ value: Policy }>();
const emit = defineEmits<{ change: [value: Policy] }>();

function checked(field: string) {
  return (
    field in value &&
    Object.entries(value).some(([name, enabled]) => name === field && enabled === true)
  );
}
function change(field: string, event: boolean) {
  emit('change', { ...value, [field]: event });
}
</script>

<template>
  <div class="divide-y divide-surface-200 dark:divide-surface-700">
    <div
      v-for="item in 'allow_register' in value ? registrationFlags : featureFlags"
      :key="item.field"
      class="flex min-w-0 flex-wrap items-center justify-between gap-3 py-3"
    >
      <label :for="item.field" class="min-w-0 break-words font-medium">{{ item.label }}</label>
      <div class="flex shrink-0 items-center gap-2">
        <span class="text-sm text-muted-color">{{ checked(item.field) ? '开启' : '关闭' }}</span>
        <ToggleSwitch
          :input-id="item.field"
          :model-value="checked(item.field)"
          @update:model-value="change(item.field, $event === true)"
        />
      </div>
    </div>
  </div>
</template>
