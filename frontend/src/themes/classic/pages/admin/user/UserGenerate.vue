<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import InputText from 'primevue/inputtext';
import Select from 'primevue/select';
import Textarea from 'primevue/textarea';
import { generatorModeOptions, type BulkMode } from '@/features/admin/bulkUserSettings';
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
const custom = defineModel<string>('custom', { required: true });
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

const draft = computed(() => {
  try {
    return parseGeneratorLines(usernameInput.value, nicknameInput.value);
  } catch {
    return [];
  }
});
const { accounts, busy: delivering, deliver } = props.result;
const displayed = computed(() => accounts.value ?? draft.value);
const canDeliver = computed(() => !!accounts.value && !delivering.value && !props.busy);

function preparePreview() {
  if (
    props.prepare({
      names: usernameInput.value,
      nicknames: nicknameInput.value,
      passwords: passwordInput.value,
    })
  ) {
    clearPasswordInput();
  }
}
</script>

<template>
  <div class="w-full min-w-0 bg-surface-0 p-4 dark:bg-surface-900 lg:p-6">
    <h1 class="mb-4 text-xl font-semibold">批量账号生成器</h1>
    <div class="mb-4 grid grid-cols-1 gap-4 lg:grid-cols-3">
      <div class="flex min-w-0 flex-col gap-2">
        <label for="generate-usernames">用户名</label>
        <Textarea
          id="generate-usernames"
          name="usernames"
          spellcheck="false"
          v-model="usernameInput"
          :rows="8"
          placeholder="每行一个用户名"
          :disabled="busy"
        />
      </div>
      <div class="flex min-w-0 flex-col gap-2">
        <div class="flex flex-wrap items-center gap-2">
          <span id="generate-user-mode-label">密码设置</span>
          <Select
            v-model="mode"
            inputId="generate-user-mode"
            ariaLabelledby="generate-user-mode-label"
            :options="modes"
            optionLabel="label"
            optionValue="value"
            optionDisabled="disabled"
            :disabled="busy"
          />
        </div>
        <Textarea
          v-if="mode === 'MANUAL_PER_ROW'"
          :key="passwordFieldKey"
          v-model="passwordInput"
          aria-label="逐行密码"
          :rows="7"
          placeholder="每行对应一个用户名"
          autocomplete="off"
          spellcheck="false"
          :disabled="busy"
        />
        <InputText
          v-else-if="mode === 'CUSTOM_UNIFORM'"
          v-model="custom"
          aria-label="统一初始密码"
          type="password"
          autocomplete="new-password"
          :disabled="busy"
        />
      </div>
      <div class="flex min-w-0 flex-col gap-2">
        <label for="generate-nicknames">昵称</label>
        <Textarea
          id="generate-nicknames"
          name="nicknames"
          v-model="nicknameInput"
          :rows="8"
          placeholder="每行对应昵称"
          :disabled="busy"
        />
      </div>
    </div>
    <slot />
    <section class="mt-4 border-t border-surface-200 pt-4 dark:border-surface-700">
      <div class="mb-4 flex flex-wrap items-center justify-between gap-2">
        <h2 class="text-lg font-medium">生成结果 · 共 {{ displayed.length }} 个账号</h2>
        <div class="flex flex-wrap gap-2">
          <Button label="复制JSON" :disabled="!canDeliver" @click="deliver('json')" />
          <Button label="导出数据" :disabled="!canDeliver" @click="deliver('excel')" />
          <Button
            label="保存用户"
            icon="pi pi-save"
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
            class="max-h-96 overflow-auto whitespace-pre-wrap p-4 pt-14 text-sm [overflow-wrap:anywhere]"
            >{{ JSON.stringify(displayed, null, 2) }}</pre>
        </div>
      </div>
    </section>
  </div>
</template>
