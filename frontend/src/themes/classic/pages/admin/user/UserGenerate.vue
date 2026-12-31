<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue';
import Button from 'primevue/button';
import InputNumber from 'primevue/inputnumber';
import InputText from 'primevue/inputtext';
import Select from 'primevue/select';
import SelectButton from 'primevue/selectbutton';
import Textarea from 'primevue/textarea';
import { generatorModeOptions, type BulkMode } from '@/features/admin/bulkUserSettings';
import { useAdminActor } from '@/features/admin/requests';
import { maxBatchUsers, type RuleGeneratorConfig } from '@/features/admin/userImport';

const props = defineProps<{
  blocked: boolean;
  busy: boolean;
  unavailable: boolean;
  applyRule: (config: RuleGeneratorConfig) => boolean;
  applyPaste: (
    columns: { names: string; nicknames: string; passwords: string },
    opts?: { preserveExistingPasswords?: boolean; silentError?: boolean },
  ) => boolean;
  clearDraft: () => void;
}>();

const mode = defineModel<BulkMode>('mode', { required: true });

type InputTab = 'rule' | 'paste';
const inputTab = ref<InputTab>('rule');
const tabOptions = computed(() => [
  { label: '按规则批量生成', value: 'rule' as const, disabled: mode.value === 'MANUAL_PER_ROW' },
  { label: '逐行粘贴', value: 'paste' as const, disabled: false },
]);

const rulePrefix = ref('stu2026_');
const ruleStart = ref<number | null>(1);
const ruleCount = ref<number | null>(50);
const rulePadWidth = ref<number | null>(3);
const ruleNicknamePrefix = ref('');

const usernameInput = ref('');
const nicknameInput = ref('');
const passwordInput = ref('');
const passwordFieldKey = ref(0);
const { user, permits } = useAdminActor();

function clearPasswordInput() {
  passwordInput.value = '';
  passwordFieldKey.value += 1;
}

watch(
  mode,
  (nextMode) => {
    clearPasswordInput();
    if (nextMode === 'MANUAL_PER_ROW') {
      inputTab.value = 'paste';
    }
  },
  { flush: 'sync' },
);
watch([user, () => permits('user:create')], clearPasswordInput, { flush: 'sync' });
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

const ruleSampleRange = computed(() => {
  const prefix = rulePrefix.value.trim();
  const start = ruleStart.value ?? 1;
  const count = ruleCount.value ?? 0;
  const pad = rulePadWidth.value ?? 0;
  if (!prefix || count < 1) return '';
  const first = `${prefix}${String(start).padStart(pad, '0')}`;
  const last = `${prefix}${String(start + count - 1).padStart(pad, '0')}`;
  return count === 1 ? first : `${first} ~ ${last}`;
});

function handleGenerateRule() {
  if (props.blocked || props.busy || mode.value === 'MANUAL_PER_ROW') return;
  props.applyRule({
    prefix: rulePrefix.value,
    start: ruleStart.value ?? 0,
    count: ruleCount.value ?? 0,
    padWidth: rulePadWidth.value ?? 0,
    nicknamePrefix: ruleNicknamePrefix.value,
  });
}

function handlePasteLiveSync() {
  if (props.busy || mode.value === 'MANUAL_PER_ROW' || inputTab.value !== 'paste') return;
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
    <div class="flex flex-wrap items-start justify-between gap-4">
      <div class="space-y-1">
        <h1 class="text-xl font-semibold text-surface-900 dark:text-surface-0 lg:text-2xl">
          批量账号生成器
        </h1>
        <p class="text-sm text-muted-color">
          支持按规则生成或逐行粘贴（最多
          {{ maxBatchUsers }} 人），随机密码模式可在导入前预览与导出草稿 Excel。
        </p>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <span
          id="generate-user-mode-label"
          class="text-sm font-medium text-surface-700 dark:text-surface-200"
          >密码方式</span
        >
        <Select
          v-model="mode"
          inputId="generate-user-mode"
          ariaLabelledby="generate-user-mode-label"
          :options="modes"
          optionLabel="label"
          optionValue="value"
          optionDisabled="disabled"
          size="small"
          class="w-36"
          :disabled="busy"
        />
      </div>
    </div>

    <section
      class="space-y-4 rounded-xl border border-surface-200 bg-surface-0 p-4 shadow-xs dark:border-surface-700 dark:bg-surface-900 lg:p-5"
    >
      <div class="flex flex-wrap items-center justify-between gap-3">
        <SelectButton
          v-model="inputTab"
          :options="tabOptions"
          optionLabel="label"
          optionValue="value"
          optionDisabled="disabled"
          :allowEmpty="false"
          :disabled="busy"
          size="small"
          aria-label="账号录入方式"
        />
        <p
          v-if="mode === 'OWNER_DEFAULT'"
          id="generate-default-password-note"
          role="note"
          class="text-xs text-muted-color"
        >
          提示：此处仅说明模式，并非实际密码；服务端将使用受限默认初始密码并要求首次登录改密，本页不展示或导出默认密码。
        </p>
      </div>

      <div v-if="inputTab === 'rule' && mode !== 'MANUAL_PER_ROW'" class="space-y-4">
        <div class="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-5">
          <div class="flex min-w-0 flex-col gap-1">
            <label
              for="rule-prefix"
              class="text-xs font-medium text-surface-700 dark:text-surface-200"
              >用户名前缀</label
            >
            <InputText
              id="rule-prefix"
              v-model="rulePrefix"
              size="small"
              placeholder="如 stu2026_"
              :disabled="busy"
            />
          </div>
          <div class="flex min-w-0 flex-col gap-1">
            <label
              for="rule-start"
              class="text-xs font-medium text-surface-700 dark:text-surface-200"
              >起始序号</label
            >
            <InputNumber
              inputId="rule-start"
              v-model="ruleStart"
              :min="0"
              :max="999999"
              :useGrouping="false"
              size="small"
              inputClass="w-full"
              :disabled="busy"
            />
          </div>
          <div class="flex min-w-0 flex-col gap-1">
            <label
              for="rule-count"
              class="text-xs font-medium text-surface-700 dark:text-surface-200"
              >生成数量（1–{{ maxBatchUsers }}）</label
            >
            <InputNumber
              inputId="rule-count"
              v-model="ruleCount"
              :min="1"
              :max="maxBatchUsers"
              :useGrouping="false"
              size="small"
              inputClass="w-full"
              :disabled="busy"
            />
          </div>
          <div class="flex min-w-0 flex-col gap-1">
            <label for="rule-pad" class="text-xs font-medium text-surface-700 dark:text-surface-200"
              >补零位数（0–6）</label
            >
            <InputNumber
              inputId="rule-pad"
              v-model="rulePadWidth"
              :min="0"
              :max="6"
              :useGrouping="false"
              size="small"
              inputClass="w-full"
              :disabled="busy"
            />
          </div>
          <div class="flex min-w-0 flex-col gap-1">
            <label
              for="rule-nickname-prefix"
              class="text-xs font-medium text-surface-700 dark:text-surface-200"
              >昵称前缀（可选）</label
            >
            <InputText
              id="rule-nickname-prefix"
              v-model="ruleNicknamePrefix"
              size="small"
              placeholder="如 队员"
              :disabled="busy"
            />
          </div>
        </div>
        <div class="flex flex-wrap items-center justify-between gap-3">
          <span class="text-xs text-muted-color">
            <template v-if="ruleSampleRange">将生成：{{ ruleSampleRange }}</template>
            <template v-else>填写前缀与数量后点击生成</template>
          </span>
          <Button
            label="生成账号列表"
            icon="pi pi-bolt"
            size="small"
            :disabled="blocked || busy"
            @click="handleGenerateRule"
          />
        </div>
      </div>

      <div v-else class="space-y-3">
        <div
          class="grid grid-cols-1 gap-3"
          :class="mode === 'MANUAL_PER_ROW' ? 'lg:grid-cols-3' : 'lg:grid-cols-2'"
        >
          <div class="flex min-w-0 flex-col gap-1">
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
              placeholder="每行一个用户名"
              :disabled="busy"
              @update:modelValue="handlePasteLiveSync"
            />
          </div>
          <div class="flex min-w-0 flex-col gap-1">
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
              placeholder="每行对应昵称，留空则默认与用户名一致"
              :disabled="busy"
              @update:modelValue="handlePasteLiveSync"
            />
          </div>
          <div v-if="mode === 'MANUAL_PER_ROW'" class="flex min-w-0 flex-col gap-1">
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
              placeholder="每行输入对应用户的初始密码（预览与导出不显示明文）"
              autocomplete="off"
              spellcheck="false"
              :disabled="busy"
            />
          </div>
        </div>
        <div class="flex flex-wrap items-center justify-between gap-2">
          <span class="text-xs text-muted-color">
            <template v-if="mode === 'MANUAL_PER_ROW'">
              按 1 开始的原始行号严格对齐用户名与密码；载入预览后密码输入框会自动清空。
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
      </div>

      <slot name="settings" />
    </section>

    <slot name="preview" />
    <slot name="result" />
  </div>
</template>
