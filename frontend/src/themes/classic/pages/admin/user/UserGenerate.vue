<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import Select from 'primevue/select';
import Textarea from 'primevue/textarea';
import {
  generatorModeOptions,
  type BulkMode,
  type GeneratorMode,
} from '@/features/admin/bulkUserSettings';
import type { useBulkUserResult } from '@/features/admin/bulkUserResult';
import { useAdminActor } from '@/features/admin/requests';
import { parseGeneratorLines } from '@/features/admin/userImport';

const props = defineProps<{
  blocked: boolean;
  busy: boolean;
  unavailable: boolean;
  result: ReturnType<typeof useBulkUserResult>;
  prepare: (columns: { names: string; nicknames: string; passwords: string }) => boolean;
}>();
const mode = defineModel<BulkMode>('mode', { required: true });
const usernameInput = ref('');
const nicknameInput = ref('');
const passwordInput = ref('');
const passwordFieldKey = ref(0);
const { user, permits } = useAdminActor();

function clearPasswordInput() {
  passwordInput.value = '';
  passwordFieldKey.value += 1;
}
watch([mode, user, () => permits('user:create')], clearPasswordInput, { flush: 'sync' });
window.addEventListener('pagehide', clearPasswordInput);
onScopeDispose(() => {
  clearPasswordInput();
  window.removeEventListener('pagehide', clearPasswordInput);
});

const modes = computed(() =>
  generatorModeOptions.map((option) => ({
    ...option,
    disabled: option.value === 'OWNER_DEFAULT' && props.unavailable,
  })),
);
const passwordPlaceholders = {
  RANDOM_ALPHANUMERIC_10: '提交时由浏览器为每位用户安全随机生成 10 位初始密码（此处无需输入）',
  OWNER_DEFAULT:
    '提交后由服务端按受限默认初始密码配置生效（非本段提示文字，首次登录强制改密；此处无需输入）',
  MANUAL_PER_ROW: '每行输入对应用户的初始密码（仅用于本次提交，预览与导出不显示明文）',
} satisfies Record<GeneratorMode, string>;
const selectedMode = computed(() => modes.value.find((option) => option.value === mode.value));

const draft = computed(() => {
  try {
    return parseGeneratorLines(usernameInput.value, nicknameInput.value);
  } catch {
    return [];
  }
});
const { accounts, busy: delivering, deliver } = props.result;
const displayed = computed(() =>
  (accounts.value ?? draft.value).map(({ username, nickname }) => ({
    username,
    nickname,
    passwordModeLabel: selectedMode.value?.label,
  })),
);
const canDeliver = computed(() => !!accounts.value && !delivering.value && !props.busy);

function preparePreview() {
  if (
    props.prepare({
      names: usernameInput.value,
      nicknames: nicknameInput.value,
      passwords: mode.value === 'MANUAL_PER_ROW' ? passwordInput.value : '',
    })
  ) {
    clearPasswordInput();
  }
}
</script>

<template>
  <div class="w-full min-w-0 bg-surface-0 p-4 dark:bg-surface-900 lg:p-6">
    <h1 class="mb-4 text-xl font-semibold lg:mb-6 lg:text-2xl">批量账号生成器</h1>
    <div class="mb-6 grid grid-cols-1 gap-3 lg:grid-cols-3 lg:gap-4">
      <div class="flex min-w-0 flex-col gap-1">
        <label class="flex min-h-9 items-center px-1 text-sm font-medium" for="generate-usernames"
          >用户名</label
        >
        <Textarea
          id="generate-usernames"
          name="usernames"
          spellcheck="false"
          v-model="usernameInput"
          :rows="10"
          class="w-full text-sm"
          placeholder="每行一个用户名"
          :disabled="busy"
        />
      </div>
      <div class="flex min-w-0 flex-col gap-1">
        <div class="flex min-h-9 items-center justify-between gap-1 px-1 text-sm font-medium">
          <span id="generate-user-mode-label">密码设置</span>
          <Select
            v-model="mode"
            inputId="generate-user-mode"
            ariaLabelledby="generate-user-mode-label"
            :options="modes"
            optionLabel="label"
            optionValue="value"
            optionDisabled="disabled"
            size="small"
            class="w-36 text-sm"
            :disabled="busy"
          />
        </div>
        <Textarea
          :key="passwordFieldKey"
          :modelValue="mode === 'MANUAL_PER_ROW' ? passwordInput : ''"
          aria-label="逐行密码"
          :aria-describedby="
            mode === 'OWNER_DEFAULT' ? 'generate-default-password-note' : undefined
          "
          :rows="10"
          class="w-full text-sm"
          :placeholder="selectedMode && passwordPlaceholders[selectedMode.value]"
          autocomplete="off"
          spellcheck="false"
          :disabled="busy || mode !== 'MANUAL_PER_ROW'"
          @update:modelValue="passwordInput = mode === 'MANUAL_PER_ROW' ? ($event ?? '') : ''"
        />
        <p
          v-if="mode === 'OWNER_DEFAULT'"
          id="generate-default-password-note"
          role="note"
          class="px-1 text-xs text-muted-color"
        >
          提示：此处仅说明模式，并非实际密码；服务端将使用受限默认初始密码并要求首次登录改密
        </p>
      </div>
      <div class="flex min-w-0 flex-col gap-1">
        <label class="flex min-h-9 items-center px-1 text-sm font-medium" for="generate-nicknames"
          >昵称</label
        >
        <Textarea
          id="generate-nicknames"
          name="nicknames"
          v-model="nicknameInput"
          :rows="10"
          class="w-full text-sm"
          placeholder="每行对应昵称"
          :disabled="busy"
        />
      </div>
    </div>
    <slot />
    <section class="border-t border-surface-200 pt-4 dark:border-surface-700 lg:pt-6">
      <div class="mb-4 flex flex-wrap items-center justify-between gap-2">
        <h2 class="text-lg font-medium">生成结果 · 共 {{ displayed.length }} 个账号</h2>
        <div class="flex flex-wrap gap-2">
          <Button
            label="复制JSON"
            icon="pi pi-copy"
            severity="info"
            size="small"
            :disabled="!canDeliver"
            @click="deliver('json')"
          />
          <Button
            label="导出数据"
            icon="pi pi-download"
            severity="secondary"
            size="small"
            :disabled="!canDeliver"
            @click="deliver('excel')"
          />
          <Button
            label="保存用户"
            icon="pi pi-save"
            severity="success"
            size="small"
            :disabled="blocked || busy"
            @click="preparePreview"
          />
        </div>
      </div>
      <div class="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <DataTable
          :value="displayed"
          :paginator="displayed.length > 10"
          :rows="10"
          size="small"
          class="min-w-0"
          :pt="{ tableContainer: { class: 'overflow-auto' } }"
        >
          <Column header="序号">
            <template #body="{ index }">{{ index + 1 }}</template>
          </Column>
          <Column field="username" header="用户名" class="[overflow-wrap:anywhere]" />
          <Column field="nickname" header="昵称" class="[overflow-wrap:anywhere]" />
          <Column field="passwordModeLabel" header="密码方式" />
        </DataTable>
        <div class="relative min-w-0 rounded-lg border border-surface-200 dark:border-surface-700">
          <Button
            class="!absolute right-2 top-2"
            icon="pi pi-copy"
            aria-label="复制预览区账号JSON"
            :disabled="!canDeliver"
            @click="deliver('json')"
          />
          <pre
            class="h-[480px] overflow-auto whitespace-pre-wrap p-4 pt-14 text-sm [overflow-wrap:anywhere]"
            >{{ JSON.stringify(displayed, null, 2) }}</pre>
        </div>
      </div>
    </section>
  </div>
</template>
