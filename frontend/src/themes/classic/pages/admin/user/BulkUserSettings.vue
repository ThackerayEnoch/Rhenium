<script setup lang="ts">
import { computed, ref } from 'vue';
import {
  bulkModeLabels,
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

function changeMode() {
  custom.value = '';
  if (mode.value === 'OWNER_DEFAULT') firstChange.value = true;
}
</script>

<template>
  <fieldset :disabled="busy" class="flex flex-wrap items-start gap-3 border-0 p-0">
    <label class="grid gap-1">
      初始化方式
      <select v-model="mode" class="rounded border bg-surface-0 p-2" @change="changeMode">
        <option
          v-for="(label, value) in bulkModeLabels"
          :key="value"
          :value="value"
          :disabled="value === 'OWNER_DEFAULT' && unavailable"
        >
          {{ label }}
        </option>
      </select>
    </label>
    <label v-if="mode === 'CUSTOM_UNIFORM'" class="grid gap-1">
      统一初始密码
      <input
        v-model="custom"
        type="password"
        autocomplete="new-password"
        class="rounded border p-2"
      />
    </label>
    <label class="grid gap-1">
      过期时间
      <input
        v-model="input"
        :type="entry === 'import' ? 'date' : 'datetime-local'"
        class="rounded border p-2"
        @input="readExpiry"
      />
    </label>
    <button type="button" class="self-center underline" @click="resetExpiry">恢复默认到期</button>
    <label v-if="entry === 'generate'" class="self-center">
      <input v-model="firstChange" type="checkbox" :disabled="mode === 'OWNER_DEFAULT'" />
      首次登录需要修改密码
    </label>
    <p v-if="unavailable" role="status" class="w-full">固定初始密码模式不可用，请选择其他方式。</p>
    <p v-if="expiryInvalid" role="alert" class="w-full">此本地时间无效，请重新选择。</p>
    <p v-else class="w-full">{{ summary }}{{ adjusted ? '（已顺延至首个有效分钟）' : '' }}</p>
  </fieldset>
</template>
