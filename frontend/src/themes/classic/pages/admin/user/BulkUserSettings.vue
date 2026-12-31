<script setup lang="ts">
import Button from 'primevue/button';
import DatePicker, { type DatePickerBlurEvent } from 'primevue/datepicker';
import InputText from 'primevue/inputtext';
import Select from 'primevue/select';
import ToggleButton from 'primevue/togglebutton';
import { useNotify } from '@/shared/notify';
import { computed, nextTick, ref, watch } from 'vue';
import {
  generatorModeOptions,
  workbookModeOptions,
  defaultBulkExpiry,
  formatBulkPickerText,
  normalizePickerExpiry,
  parseBulkPickerText,
  type BulkEntry,
  type BulkMode,
} from '@/features/admin/bulkUserSettings';

const props = defineProps<{
  entry: BulkEntry;
  unavailable: boolean;
  busy: boolean;
  customFieldKey?: number;
}>();
const mode = defineModel<BulkMode>('mode', { required: true });
const custom = defineModel<string>('custom', { required: true });
const firstChange = defineModel<boolean>('firstChange', { required: true });
const expiry = defineModel<Date | null>('expiry', { required: true });
const expiryInvalid = defineModel<boolean>('expiryInvalid', { required: true });
const initial = defaultBulkExpiry(props.entry);
const pickerModel = ref<Date | null>(initial.date);
const pickerField = ref<HTMLElement>();
const rawText = ref(formatBulkPickerText(initial.date, props.entry));
const adjusted = ref(initial.adjusted);
let inputRevision = 0;
expiry.value = initial.date;
expiryInvalid.value = false;

function commitExpiry(date: Date | null) {
  if (pickerModel.value?.getTime() !== date?.getTime()) pickerModel.value = date;
  expiry.value = date;
  expiryInvalid.value = false;
}

function rejectExpiry() {
  expiry.value = null;
  expiryInvalid.value = true;
}

function readText(text: string) {
  inputRevision += 1;
  rawText.value = text;
  adjusted.value = false;
  try {
    commitExpiry(parseBulkPickerText(text, props.entry));
  } catch {
    rejectExpiry();
  }
}

function onRawInput(event: Event) {
  if (event.target instanceof HTMLInputElement) readText(event.target.value);
}

function onRawBlur({ value }: DatePickerBlurEvent) {
  const modelText = pickerModel.value ? formatBulkPickerText(pickerModel.value, props.entry) : '';
  if (value !== rawText.value && value !== modelText) readText(value);
  // PrimeVue rewrites the field on blur, even when its last parse failed.
  syncPickerText();
}

function syncPickerText() {
  void nextTick(() => {
    const input = pickerField.value?.querySelector('input');
    if (input && input.value !== rawText.value) input.value = rawText.value;
  });
}

function clearExpiry() {
  readText('');
  pickerModel.value = null;
  syncPickerText();
}

function onModelUpdate(value: Date | Date[] | (Date | null)[] | null | undefined) {
  const revision = inputRevision;
  // An update emitted during typing precedes the picker's native input event.
  void nextTick(() => {
    if (revision === inputRevision && (value == null || value instanceof Date)) {
      applyPickerValue(value);
    }
  });
}

function applyPickerValue(value?: Date | null) {
  if (value == null) {
    clearExpiry();
    return;
  }
  adjusted.value = false;
  rawText.value = formatBulkPickerText(value, props.entry);
  try {
    commitExpiry(normalizePickerExpiry(value, props.entry));
  } catch {
    rejectExpiry();
  }
  syncPickerText();
}

function resetExpiry() {
  const preset = defaultBulkExpiry(props.entry);
  rawText.value = formatBulkPickerText(preset.date, props.entry);
  adjusted.value = preset.adjusted;
  pickerModel.value = preset.date;
  expiry.value = preset.date;
  expiryInvalid.value = false;
}

const modes = computed(() =>
  (props.entry === 'generate' ? generatorModeOptions : workbookModeOptions).map((option) => ({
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
</script>

<template>
  <fieldset :disabled="busy" class="m-0 min-w-0 border-0 p-0">
    <div
      v-if="entry === 'import'"
      class="grid grid-cols-1 gap-4"
      :class="mode === 'CUSTOM_UNIFORM' ? 'md:grid-cols-3' : 'md:grid-cols-2'"
    >
      <div class="flex min-w-0 flex-col gap-1.5">
        <div class="flex min-h-6 items-center">
          <span
            id="import-user-mode-label"
            class="text-xs font-medium text-surface-700 dark:text-surface-200"
            >初始化方式</span
          >
        </div>
        <Select
          v-model="mode"
          inputId="import-user-mode"
          ariaLabelledby="import-user-mode-label"
          :options="modes"
          optionLabel="label"
          optionValue="value"
          optionDisabled="disabled"
          size="small"
          class="w-full"
          :disabled="busy"
        />
      </div>

      <div v-if="mode === 'CUSTOM_UNIFORM'" class="flex min-w-0 flex-col gap-1.5">
        <div class="flex min-h-6 items-center">
          <label
            for="import-uniform-password"
            class="text-xs font-medium text-surface-700 dark:text-surface-200"
            >统一初始密码</label
          >
        </div>
        <InputText
          :key="customFieldKey ?? 0"
          id="import-uniform-password"
          v-model="custom"
          type="password"
          autocomplete="new-password"
          placeholder="请输入统一初始密码…"
          size="small"
          :disabled="busy"
          class="w-full min-w-0"
        />
      </div>

      <div ref="pickerField" class="flex min-w-0 flex-col gap-1.5">
        <div class="flex min-h-6 items-center justify-between gap-2">
          <label
            for="bulk-user-expiry"
            class="text-xs font-medium text-surface-700 dark:text-surface-200"
            >过期时间</label
          >
          <Button
            type="button"
            label="恢复默认到期"
            severity="secondary"
            size="small"
            text
            class="!h-auto !px-1.5 !py-0 !text-xs"
            @click="resetExpiry"
          />
        </div>
        <DatePicker
          inputId="bulk-user-expiry"
          name="bulk-expiry"
          :modelValue="pickerModel"
          dateFormat="yy/mm/dd"
          showIcon
          iconDisplay="input"
          showButtonBar
          :showOnFocus="false"
          :showTime="false"
          hourFormat="24"
          size="small"
          :disabled="busy"
          :invalid="expiryInvalid"
          class="w-full min-w-0"
          inputClass="w-full min-w-0"
          :pt="{
            pcInputText: {
              root: {
                value: rawText,
                inputmode: 'text',
                'aria-describedby': expiryInvalid ? 'bulk-user-expiry-error' : undefined,
              },
            },
          }"
          @input="onRawInput"
          @blur="onRawBlur"
          @update:modelValue="onModelUpdate"
          @date-select="applyPickerValue"
          @clear-click="clearExpiry"
        />
      </div>
    </div>

    <div v-else class="grid grid-cols-1 gap-4 md:grid-cols-3">
      <div class="flex min-w-0 flex-col gap-1.5">
        <div class="flex min-h-6 items-center">
          <span
            id="generate-user-mode-label"
            class="text-xs font-medium text-surface-700 dark:text-surface-200"
            >密码方式</span
          >
        </div>
        <Select
          v-model="mode"
          inputId="generate-user-mode"
          ariaLabelledby="generate-user-mode-label"
          :options="modes"
          optionLabel="label"
          optionValue="value"
          optionDisabled="disabled"
          size="small"
          class="w-full"
          :disabled="busy"
        />
      </div>

      <div ref="pickerField" class="flex min-w-0 flex-col gap-1.5">
        <div class="flex min-h-6 items-center justify-between gap-2">
          <label
            for="bulk-user-expiry"
            class="text-xs font-medium text-surface-700 dark:text-surface-200"
            >过期时间</label
          >
          <Button
            type="button"
            label="恢复默认到期"
            severity="secondary"
            size="small"
            text
            class="!h-auto !px-1.5 !py-0 !text-xs"
            @click="resetExpiry"
          />
        </div>
        <DatePicker
          inputId="bulk-user-expiry"
          name="bulk-expiry"
          :modelValue="pickerModel"
          dateFormat="yy/mm/dd"
          showIcon
          iconDisplay="input"
          showButtonBar
          :showOnFocus="false"
          :showTime="true"
          hourFormat="24"
          size="small"
          :disabled="busy"
          :invalid="expiryInvalid"
          class="w-full min-w-0"
          inputClass="w-full min-w-0"
          :pt="{
            pcInputText: {
              root: {
                value: rawText,
                inputmode: 'text',
                'aria-describedby': expiryInvalid ? 'bulk-user-expiry-error' : undefined,
              },
            },
          }"
          @input="onRawInput"
          @blur="onRawBlur"
          @update:modelValue="onModelUpdate"
          @date-select="applyPickerValue"
          @clear-click="clearExpiry"
        />
      </div>

      <div class="flex min-w-0 flex-col gap-1.5">
        <div class="flex min-h-6 items-center">
          <span class="text-xs font-medium text-surface-700 dark:text-surface-200"
            >首次登录需要修改密码</span
          >
        </div>
        <div>
          <ToggleButton
            :modelValue="mode === 'OWNER_DEFAULT' || firstChange"
            onLabel="是"
            offLabel="否"
            onIcon="pi pi-check"
            offIcon="pi pi-times"
            size="small"
            aria-label="首次登录需要修改密码"
            :disabled="busy || mode === 'OWNER_DEFAULT'"
            @update:modelValue="firstChange = $event"
          />
        </div>
      </div>
    </div>

    <div v-if="mode === 'OWNER_DEFAULT' || adjusted || expiryInvalid" class="mt-3 space-y-2">
      <p
        v-if="entry === 'import' && mode === 'OWNER_DEFAULT'"
        role="note"
        class="rounded-lg border border-sky-200 bg-sky-50/70 px-3 py-2 text-xs text-sky-900 dark:border-sky-800/80 dark:bg-sky-950/30 dark:text-sky-200"
      >
        提示：固定初始密码由服务端受限配置生效并强制首次登录改密，本页不展示或导出默认密码。
      </p>
      <p
        v-else-if="entry === 'generate' && mode === 'OWNER_DEFAULT'"
        id="generate-default-password-note"
        role="note"
        class="rounded-lg border border-sky-200 bg-sky-50/70 px-3 py-2 text-xs text-sky-900 dark:border-sky-800/80 dark:bg-sky-950/30 dark:text-sky-200"
      >
        提示：此处仅说明模式，并非实际密码；服务端将使用受限默认初始密码并要求首次登录改密，本页不展示或导出默认密码。
      </p>
      <p v-if="adjusted" class="text-xs text-muted-color" role="status">已顺延至首个有效分钟</p>
      <p
        v-if="expiryInvalid"
        id="bulk-user-expiry-error"
        class="text-xs text-red-700 dark:text-red-300"
        role="status"
      >
        此本地时间无效，请重新选择。
      </p>
    </div>
  </fieldset>
</template>
