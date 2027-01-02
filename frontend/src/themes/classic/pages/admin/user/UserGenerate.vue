<script setup lang="ts">
import { onScopeDispose, ref, watch } from 'vue';
import Button from 'primevue/button';
import Textarea from 'primevue/textarea';
import type { BulkMode } from '@/features/admin/bulkUserSettings';
import { useAdminActor } from '@/features/admin/requests';
import { maxBatchUsers } from '@/features/admin/userImport';

const props = defineProps<{
  blocked: boolean;
  busy: boolean;
  unavailable?: boolean;
  applyPaste: (
    columns: { names: string; nicknames: string; passwords: string },
    opts?: { preserveExistingPasswords?: boolean; silentError?: boolean },
  ) => boolean;
  clearDraft: () => void;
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

watch(mode, clearPasswordInput, { flush: 'sync' });
watch([user, () => permits('user:create')], clearPasswordInput, { flush: 'sync' });
window.addEventListener('pagehide', clearPasswordInput);
onScopeDispose(() => {
  clearPasswordInput();
  window.removeEventListener('pagehide', clearPasswordInput);
});

function handlePasteLiveSync() {
  if (props.busy || mode.value === 'MANUAL_PER_ROW') return;
  if (!usernameInput.value.trim() && !nicknameInput.value.trim()) {
    props.clearDraft();
    return;
  }
  props.applyPaste(
    {
      names: usernameInput.value,
      nicknames: nicknameInput.value,
      passwords: '',
    },
    { preserveExistingPasswords: true, silentError: true },
  );
}

function handleApplyPaste() {
  if (props.blocked || props.busy) return;
  const ok = props.applyPaste(
    {
      names: usernameInput.value,
      nicknames: nicknameInput.value,
      passwords: mode.value === 'MANUAL_PER_ROW' ? passwordInput.value : '',
    },
    { preserveExistingPasswords: mode.value !== 'MANUAL_PER_ROW', silentError: false },
  );
  if (ok && mode.value === 'MANUAL_PER_ROW') {
    clearPasswordInput();
  }
}
</script>

<template>
  <div class="w-full min-w-0 space-y-5 bg-surface-0 p-4 dark:bg-surface-900 lg:p-6">
    <div class="space-y-1">
      <h1 class="text-xl font-semibold text-surface-900 dark:text-surface-0 lg:text-2xl">
        批量账号生成器
      </h1>
      <p class="text-sm text-muted-color">
        每行粘贴账号即可实时预览，最多
        {{ maxBatchUsers }} 人；随机生成模式支持导入前预览密码并导出草稿 Excel。
      </p>
    </div>

    <section
      aria-label="账号策略设置"
      class="space-y-4 rounded-xl border border-surface-200 bg-surface-0 p-4 shadow-xs dark:border-surface-700 dark:bg-surface-900 lg:p-5"
    >
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex items-center gap-2.5">
          <span
            class="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-primary/10 text-xs font-semibold text-primary tabular-nums"
            aria-hidden="true"
            >1</span
          >
          <h2 class="text-base font-semibold text-surface-900 dark:text-surface-0">账号策略设置</h2>
        </div>
        <span class="text-xs text-muted-color">应用于当前预览及即将创建的全部账号</span>
      </div>
      <slot name="settings" />
    </section>

    <section
      aria-label="逐行粘贴账号"
      class="space-y-4 rounded-xl border border-surface-200 bg-surface-0 p-4 shadow-xs dark:border-surface-700 dark:bg-surface-900 lg:p-5"
    >
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex items-center gap-2.5">
          <span
            class="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-primary/10 text-xs font-semibold text-primary tabular-nums"
            aria-hidden="true"
            >2</span
          >
          <h2 class="text-base font-semibold text-surface-900 dark:text-surface-0">逐行粘贴账号</h2>
        </div>
        <span class="text-xs text-muted-color">每行一条记录，可直接从电子表格按列复制粘贴</span>
      </div>

      <div
        class="grid grid-cols-1 gap-4"
        :class="mode === 'MANUAL_PER_ROW' ? 'lg:grid-cols-3' : 'lg:grid-cols-2'"
      >
        <div class="flex min-w-0 flex-col gap-1.5">
          <label
            class="text-xs font-medium text-surface-700 dark:text-surface-200"
            for="generate-usernames"
            >用户名（每行一个，最多 {{ maxBatchUsers }} 行）</label
          >
          <Textarea
            id="generate-usernames"
            name="usernames"
            spellcheck="false"
            v-model="usernameInput"
            :rows="8"
            class="w-full font-mono text-sm"
            placeholder="每行输入一个用户名，如 stu2026_001…"
            :disabled="busy"
            @update:modelValue="handlePasteLiveSync"
          />
        </div>
        <div class="flex min-w-0 flex-col gap-1.5">
          <label
            class="text-xs font-medium text-surface-700 dark:text-surface-200"
            for="generate-nicknames"
            >昵称（可选，按行号对应）</label
          >
          <Textarea
            id="generate-nicknames"
            name="nicknames"
            v-model="nicknameInput"
            :rows="8"
            class="w-full text-sm"
            placeholder="每行对应昵称，留空则默认与用户名一致…"
            :disabled="busy"
            @update:modelValue="handlePasteLiveSync"
          />
        </div>
        <div v-if="mode === 'MANUAL_PER_ROW'" class="flex min-w-0 flex-col gap-1.5">
          <label
            class="text-xs font-medium text-surface-700 dark:text-surface-200"
            for="generate-passwords"
            >逐行密码（仅用于本次提交，载入后立即清空输入框）</label
          >
          <Textarea
            id="generate-passwords"
            :key="passwordFieldKey"
            v-model="passwordInput"
            aria-label="逐行密码"
            :rows="8"
            class="w-full font-mono text-sm"
            placeholder="每行输入对应用户的初始密码（预览与导出不显示明文）…"
            autocomplete="off"
            spellcheck="false"
            :disabled="busy"
          />
        </div>
      </div>

      <div class="flex flex-wrap items-center justify-between gap-3 pt-1">
        <span class="text-xs text-muted-color">
          <template v-if="mode === 'MANUAL_PER_ROW'">
            按 1 开始的原始行号严格对齐用户名与密码；手动密码不校验强密码复杂度（仅要求非空、不超过
            128 字符、不含控制字符且不可为 reset），载入预览后密码输入框会自动清空。
          </template>
          <template v-else>
            粘贴或修改昵称时保留已有行的随机密码；点击「应用到预览表」可校验空行与对齐错误。
          </template>
        </span>
        <Button
          :label="mode === 'MANUAL_PER_ROW' ? '载入预览列表' : '应用到预览表'"
          icon="pi pi-list-check"
          size="small"
          :disabled="blocked || busy"
          @click="handleApplyPaste"
        />
      </div>
    </section>

    <slot name="preview" />
    <slot name="result" />
  </div>
</template>
