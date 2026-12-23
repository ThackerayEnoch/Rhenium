<script setup lang="ts">
import Button from 'primevue/button';
import InputText from 'primevue/inputtext';
import Select from 'primevue/select';
import ToggleButton from 'primevue/togglebutton';
import { useNotify } from '@/shared/notify';
import { computed, ref, watch } from 'vue';
import {
  workbookModeOptions,
  defaultBulkExpiry,
  expiryLabel,
  manualBulkExpiry,
  type BulkEntry,
  type BulkMode,
} from '@/features/admin/bulkUserSettings';

const props = defineProps<{ entry: BulkEntry; unavailable: boolean; busy: boolean }>();
const mode = defineModel<BulkMode>('mode', { required: true });
const custom = defineModel<string>('custom', { required: true });
const firstChange = defineModel<boolean>('firstChange', { required: true });
const expiry = defineModel<Date | null>('expiry', { required: true });
const expiryInvalid = defineModel<boolean>('expiryInvalid', { required: true });
const initial = defaultBulkExpiry(props.entry);
const input = ref(initial.input);
const adjusted = ref(initial.adjusted);
const zone = ref(initial.zone);
expiry.value = initial.date;
expiryInvalid.value = false;

const summary = computed(() => expiryLabel(expiry.value, zone.value));

function readExpiry() {
  adjusted.value = false;
  zone.value = Intl.DateTimeFormat().resolvedOptions().timeZone;
  try {
    expiry.value = manualBulkExpiry(input.value, props.entry);
    expiryInvalid.value = false;
  } catch {
    expiry.value = null;
    expiryInvalid.value = true;
  }
}

function resetExpiry() {
  const preset = defaultBulkExpiry(props.entry);
  input.value = preset.input;
  zone.value = preset.zone;
  adjusted.value = preset.adjusted;
  expiry.value = preset.date;
  expiryInvalid.value = false;
}

const modes = computed(() =>
  workbookModeOptions.map((option) => ({
    ...option,
    disabled: option.value === 'OWNER_DEFAULT' && props.unavailable,
  })),
);
const notify = useNotify();
watch(
  () => props.unavailable,
  (value) => {
    if (value) notify.warn('固定初始密码模式不可用，请选择其他方式。');
  },
  { immediate: true },
);
watch(expiryInvalid, (value) => {
  if (value) notify.error('此本地时间无效，请重新选择。');
});
</script>

<template>
  <fieldset :disabled="busy" class="flex min-w-0 flex-wrap items-end gap-3 border-0 p-0">
    <div v-if="entry === 'import'" class="grid min-w-0 gap-1">
      <span id="import-user-mode-label">初始化方式</span>
      <Select
        v-model="mode"
        inputId="import-user-mode"
        ariaLabelledby="import-user-mode-label"
        :options="modes"
        optionLabel="label"
        optionValue="value"
        optionDisabled="disabled"
        :disabled="busy"
      />
    </div>
    <div v-if="entry === 'import' && mode === 'CUSTOM_UNIFORM'" class="grid min-w-0 gap-1">
      <label for="import-uniform-password">统一初始密码</label>
      <InputText
        id="import-uniform-password"
        v-model="custom"
        type="password"
        autocomplete="new-password"
        :disabled="busy"
        class="min-w-0"
      />
    </div>
    <div class="grid min-w-0 gap-1">
      <label for="bulk-user-expiry">过期时间</label>
      <InputText
        id="bulk-user-expiry"
        name="bulk-expiry"
        v-model="input"
        :type="entry === 'import' ? 'date' : 'datetime-local'"
        :disabled="busy"
        :invalid="expiryInvalid"
        class="max-w-full"
        @input="readExpiry"
      />
    </div>
    <Button type="button" label="恢复默认到期" severity="secondary" text @click="resetExpiry" />
    <ToggleButton
      v-if="entry === 'generate'"
      v-model="firstChange"
      onLabel="首次登录需要修改密码"
      offLabel="首次登录无需修改密码"
      aria-label="首次登录需要修改密码"
      :disabled="busy || mode === 'OWNER_DEFAULT'"
    />
    <p class="w-full text-sm text-surface-600 dark:text-surface-300">
      {{ summary }}{{ adjusted ? '（已顺延至首个有效分钟）' : '' }}
    </p>
  </fieldset>
</template>
