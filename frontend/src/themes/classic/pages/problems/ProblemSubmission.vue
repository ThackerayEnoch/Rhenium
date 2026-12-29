<script setup lang="ts">
import { computed, nextTick, ref, shallowRef, watch } from 'vue';
import { useRoute, useRouter, type RouteLocationRaw } from 'vue-router';
import { cpp } from '@codemirror/lang-cpp';
import { oneDark } from '@codemirror/theme-one-dark';
import type { EditorState } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import CodeMirror from 'vue-codemirror6';
import Button from 'primevue/button';
import Dialog from 'primevue/dialog';
import ProgressSpinner from 'primevue/progressspinner';
import Select from 'primevue/select';
import Tag from 'primevue/tag';
import { useNotify } from '@/shared/notify';
import { apiErrorMessage, isAuthHandled } from '@/api/errors';
import type { Language } from '@/features/submissions/api';
import { useFeaturePolicy } from '@/features/policy/queries';
import { formatLanguageName } from '@/features/submissions/languageDisplay';
import {
  resolvePreferredLanguageId,
  savePreferredLanguage,
} from '@/features/submissions/languagePreference';
import { isJudging, useSubmissionPolling } from '@/features/submissions/progress';
import { useSubmissionWorkspace } from '@/features/submissions/workspace';
import { formatLength, formatMemory, statusClassMap, statusMap } from '../submissions/presentation';

const {
  problem,
  contestId,
  submitAllowed = true,
} = defineProps<{
  problem: {
    id: number;
    title?: string;
    display_id?: string | null;
    languages: readonly Pick<Language, 'id' | 'name'>[];
  };
  contestId?: number;
  submitAllowed?: boolean;
}>();
const problemTitle = computed(() => problem.title?.trim() ?? '');
const problemBadge = computed(() => {
  const displayId = problem.display_id?.trim();
  if (contestId !== undefined && displayId) return `题目 ${displayId}`;
  if (displayId) return /^\d+$/.test(displayId) ? `题目 #${displayId}` : `题目 ${displayId}`;
  return `题目 #${problem.id}`;
});
const emit = defineEmits<{ settled: [problemId: number] }>();
const router = useRouter();
const route = useRoute();
const notify = useNotify();
const workspace = useSubmissionWorkspace();
const policy = useFeaturePolicy();
const submissionPolicyState = policy.state('allow_submission');
const submissionBlocked = computed(() => submissionPolicyState.value === 'closed');
const policyFailed = computed(() => submissionPolicyState.value === 'failed');
const policyPending = computed(() => submissionPolicyState.value === 'pending');

const visible = ref(false);
const submitTrigger = ref<InstanceType<typeof Button>>();
const lang = cpp();
const extensions = shallowRef([oneDark]);
const draft = computed(() => workspace.getDraft(problem.id, contestId));
const encoder = new TextEncoder();
const maxCodeBytes = 65_536;
const codeBytes = computed(() => encoder.encode(draft.value?.code ?? '').length);
const formattedCodeSize = computed(() => formatLength(codeBytes.value));
const codeLines = computed(() => {
  const text = draft.value?.code ?? '';
  return text ? text.split('\n').length : 0;
});
const codeTooLarge = computed(() => codeBytes.value > maxCodeBytes);
const languageOptions = computed(() =>
  problem.languages.map((language) => ({ ...language, label: formatLanguageName(language.name) })),
);
const submissionStatus = computed(() => draft.value?.result);
const completedCases = computed(
  () => submissionStatus.value?.completed_cases ?? submissionStatus.value?.passed_cases,
);
const showStatusDialog = computed({
  get: () => draft.value?.resultOpen ?? false,
  set: (value) => {
    if (draft.value) draft.value.resultOpen = value;
  },
});
function openInNewTab(location: RouteLocationRaw) {
  window.open(router.resolve(location).href, '_blank', 'noopener');
}

const records = computed(() => ({
  name: contestId === undefined ? 'Submissions' : 'ContestSubmissions',
  params: contestId === undefined ? {} : { contestId },
  query: { problem_id: problem.id },
}));
const problemList = computed(() =>
  contestId === undefined
    ? { name: 'Problems' }
    : { name: 'ContestProblems', params: { contestId } },
);
const rank = computed(() => ({ name: 'ContestRank', params: { contestId } }));

const pendingIds = computed(() => {
  const current = submissionStatus.value;
  return showStatusDialog.value && current && isJudging(current.status) ? [current.submit_id] : [];
});
const { error: pollingError, retry } = useSubmissionPolling(
  pendingIds,
  (status) => {
    if (draft.value?.result?.submit_id !== status.submit_id) return;
    draft.value.result = status;
    if (!isJudging(status.status)) emit('settled', problem.id);
  },
  1000,
  (reason) => {
    if (!isAuthHandled(reason))
      notify.error(apiErrorMessage(reason, '评测状态暂时无法获取，请重试。'));
  },
);

function openEditor() {
  if (!submitAllowed || submissionBlocked.value || policyPending.value || policyFailed.value)
    return;
  const current = workspace.open(problem.id, contestId);
  if (!current) {
    const redirect = router.resolve({ path: route.path, query: { ...route.query, submit: '1' } });
    void router.push({ name: 'Login', query: { redirect: redirect.fullPath } });
    return;
  }
  current.resultOpen = false;
  if (!problem.languages.some(({ id }) => current.language === id)) {
    current.language = resolvePreferredLanguageId(problem.languages);
  }
  visible.value = true;
}

function handleLanguageChange(languageId: number | undefined) {
  if (!draft.value) return;
  draft.value.language = languageId;
  const chosen = problem.languages.find((item) => item.id === languageId);
  if (chosen) savePreferredLanguage(chosen);
}

function submitDraft() {
  void workspace.submit(problem.id, problem.languages, contestId);
}

watch(
  [() => route.query.submit, workspace.activeUser, submissionPolicyState],
  ([intent, userId, policyState]) => {
    if (userId === undefined) visible.value = false;
    if (intent !== '1' || userId === undefined) return;
    if (policyState === 'pending') return;
    void nextTick(() => {
      if (!submitTrigger.value || route.query.submit !== '1') return;
      if (policyState === 'open') {
        submitTrigger.value.$el.focus();
        openEditor();
      }
      if (policyState === 'closed' || policyState === 'failed') return;
      const { submit: _intent, ...query } = route.query;
      void router.replace({ query, hash: route.hash });
    });
  },
  { immediate: true },
);

watch(
  () => draft.value?.result?.submit_id,
  (id) => {
    if (!id) return;
    visible.value = false;
    if (submissionStatus.value && !isJudging(submissionStatus.value.status)) {
      emit('settled', problem.id);
    }
    notify.success('提交成功', '您的代码已提交成功');
  },
);
watch(
  () => draft.value?.error,
  (message) => {
    if (message && visible.value) {
      notify.error('提交失败', message);
    }
  },
);

function restoreEditor({ view }: { view: EditorView }) {
  const state = draft.value?.editorState;
  if (state) {
    view.setState(state);
    // Reconfigure with the new wrapper's extensions and listeners, retaining history.
    extensions.value = [oneDark];
  }
}

function rememberEditor(state: EditorState) {
  if (draft.value) draft.value.editorState = state;
}

function clearCode() {
  if (!draft.value || draft.value.submitting) return;
  draft.value.code = '';
  draft.value.editorState = undefined;
}
watch(
  submissionPolicyState,
  (state) => {
    if (state === 'closed' && !draft.value?.error) notify.warn('当前暂不允许提交评测。');
    if (state === 'failed' && !draft.value?.error) notify.error('暂时无法读取提交设置，请重试。');
  },
  { immediate: true },
);
</script>

<template>
  <div class="mt-4 space-y-2">
    <!-- 主要操作按钮 -->
    <Button
      v-if="submitAllowed"
      ref="submitTrigger"
      class="w-full bg-blue-500 hover:bg-blue-600 text-white font-medium"
      :disabled="submissionBlocked || policyPending || policyFailed"
      @click="openEditor"
    >
      提交解答
    </Button>
    <Button
      v-if="submitAllowed && policyFailed"
      type="button"
      label="重试读取设置"
      severity="secondary"
      text
      @click="policy.retry"
    />

    <!-- 辅助操作按钮组 -->
    <div class="flex flex-wrap gap-2">
      <Button
        v-if="contestId !== undefined"
        @click="router.push(rank)"
        class="flex-1 text-purple-500 hover:text-purple-700 border border-gray-200 font-medium"
        outlined
      >
        排行榜
      </Button>
      <Button
        @click="router.push(records)"
        class="flex-1 text-gray-600 hover:text-gray-800 border border-gray-200 font-medium"
        outlined
      >
        提交记录
      </Button>
      <Button
        v-if="contestId !== undefined"
        @click="router.push(problemList)"
        class="flex-1 text-green-500 hover:text-green-700 border border-gray-200 font-medium"
        outlined
      >
        返回竞赛
      </Button>
    </div>
  </div>
  <Dialog
    v-model:visible="visible"
    :modal="true"
    :style="{ width: '58rem', maxWidth: '94vw' }"
    :draggable="false"
    :close-button-props="{ 'aria-label': '关闭', severity: 'secondary', text: true, rounded: true }"
  >
    <template #header>
      <div class="flex min-w-0 flex-1 items-center gap-2.5 pr-4">
        <span
          class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
          aria-hidden="true"
        >
          <i class="pi pi-code text-sm" />
        </span>
        <span class="shrink-0 text-base font-semibold text-color">代码提交</span>
        <Tag :value="problemBadge" severity="secondary" class="shrink-0 !text-xs" />
        <span
          v-if="problemTitle"
          class="min-w-0 truncate text-sm font-medium text-muted-color"
          :title="problemTitle"
        >
          {{ problemTitle }}
        </span>
      </div>
    </template>
    <form v-if="draft" @submit.prevent="submitDraft" class="flex flex-col gap-4">
      <!-- 顶部工具条 -->
      <div
        class="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-surface-200 bg-surface-50 px-3.5 py-2.5 dark:border-surface-700 dark:bg-surface-800/60"
      >
        <div class="flex flex-wrap items-center gap-2.5">
          <label for="submission-language" class="text-sm font-medium text-color">编程语言</label>
          <Select
            :model-value="draft.language"
            :options="languageOptions"
            option-label="label"
            option-value="id"
            input-id="submission-language"
            placeholder="选择语言"
            class="w-56 max-w-full"
            size="small"
            :filter="true"
            :filter-fields="['label', 'name']"
            required
            @update:model-value="handleLanguageChange"
          />
        </div>
        <div class="flex flex-wrap items-center gap-2.5">
          <span
            class="text-xs tabular-nums"
            :class="
              codeTooLarge ? 'font-semibold text-red-600 dark:text-red-400' : 'text-muted-color'
            "
          >
            {{ codeLines }} 行 · {{ formattedCodeSize }} / 64 KiB
          </span>
          <Button
            type="button"
            label="清空代码"
            icon="pi pi-eraser"
            severity="secondary"
            text
            size="small"
            :disabled="!draft.code || draft.submitting"
            @click="clearCode"
          />
        </div>
      </div>

      <!-- 代码编辑区 -->
      <div
        class="submission-code-editor flex h-[min(55vh,460px)] min-h-[380px] flex-col overflow-hidden rounded-xl border border-surface-200 bg-[#282C34] dark:border-surface-700"
      >
        <CodeMirror
          v-model:model-value="draft.code"
          @ready="restoreEditor"
          @change="rememberEditor"
          :dark="true"
          :extensions="extensions"
          basic
          :lang="lang"
          class="h-full w-full flex-1 bg-[#282C34]"
          :tab-size="4"
        />
      </div>

      <!-- 底部操作栏 -->
      <div
        class="flex flex-wrap items-center justify-end gap-2.5 border-t border-surface-200 pt-3.5 dark:border-surface-800"
      >
        <Button
          v-if="policyFailed"
          type="button"
          label="重试读取设置"
          severity="secondary"
          text
          @click="policy.retry"
        />
        <Button label="取消" severity="secondary" text @click="visible = false" />
        <Button
          type="submit"
          label="提交代码"
          icon="pi pi-send"
          :loading="draft.submitting"
          :disabled="!draft.language || submissionBlocked || policyPending || policyFailed"
        />
      </div>
    </form>
  </Dialog>

  <Dialog
    v-model:visible="showStatusDialog"
    header="提交状态"
    :modal="true"
    :closable="false"
    :style="{ width: '450px' }"
    :draggable="false"
  >
    <div class="flex flex-col items-center justify-center p-4 space-y-6">
      <div v-if="submissionStatus" class="text-center w-full">
        <div class="mb-6">
          <span
            :class="statusClassMap[submissionStatus.status]"
            class="p-3 px-8 text-xl font-bold inline-block rounded-md shadow-sm transition-all duration-300"
          >
            {{ statusMap[submissionStatus.status] }}
          </span>
        </div>

        <div
          v-if="isJudging(submissionStatus.status)"
          class="mb-4 flex flex-col items-center justify-center"
        >
          <Button v-if="pollingError" label="重试获取状态" outlined @click="retry" />
          <ProgressSpinner v-else style="width: 50px; height: 50px" strokeWidth="4" />
          <span
            v-if="completedCases != null"
            class="mt-2 text-sm text-gray-600 dark:text-gray-300"
            role="status"
          >
            {{
              submissionStatus.total_cases == null
                ? `已运行 ${completedCases} 个测试点`
                : `已运行 ${completedCases} / ${submissionStatus.total_cases} 个测试点`
            }}
          </span>
          <span
            v-if="submissionStatus.queue_ahead != null"
            class="mt-2 text-gray-500 dark:text-gray-400 text-sm"
          >
            前方还有 {{ submissionStatus.queue_ahead }} 个待评测提交
          </span>
        </div>

        <div v-if="!isJudging(submissionStatus.status)" class="grid grid-cols-2 gap-4 w-full mt-2">
          <div
            class="flex flex-col items-center p-4 bg-gray-50 dark:bg-gray-700 rounded-xl border border-gray-100 dark:border-gray-600"
          >
            <span
              class="text-xs text-gray-500 dark:text-gray-400 mb-1 uppercase tracking-wider font-bold"
              >运行时间</span
            >
            <span class="text-xl font-mono font-bold text-gray-800 dark:text-gray-100">{{
              submissionStatus.time_ms == null ? '—' : `${submissionStatus.time_ms}ms`
            }}</span>
          </div>
          <div
            class="flex flex-col items-center p-4 bg-gray-50 dark:bg-gray-700 rounded-xl border border-gray-100 dark:border-gray-600"
          >
            <span
              class="text-xs text-gray-500 dark:text-gray-400 mb-1 uppercase tracking-wider font-bold"
              >运行内存</span
            >
            <span class="text-xl font-mono font-bold text-gray-800 dark:text-gray-100">{{
              submissionStatus.memory_kb == null ? '—' : formatMemory(submissionStatus.memory_kb)
            }}</span>
          </div>
        </div>
      </div>
      <div v-else class="flex flex-col items-center py-8">
        <ProgressSpinner style="width: 40px; height: 40px" />
        <span class="mt-2 text-gray-500">获取状态中...</span>
      </div>

      <div
        class="flex flex-col w-full space-y-3 pt-4 border-t border-gray-100 dark:border-gray-700"
      >
        <div class="flex space-x-2">
          <Button
            @click="openInNewTab(records)"
            label="提交记录"
            class="flex-1"
            severity="info"
            outlined
          />
          <Button
            @click="openInNewTab(problemList)"
            label="题目列表"
            class="flex-1"
            severity="warning"
            outlined
          />
          <Button
            v-if="contestId !== undefined"
            @click="openInNewTab(rank)"
            label="查看榜单"
            class="flex-1"
            severity="help"
            outlined
          />
          <Button
            v-if="submissionStatus"
            @click="
              openInNewTab({
                name: 'Submission',
                params: { submissionId: submissionStatus.submit_id },
              })
            "
            label="查看详情"
            class="flex-1"
            severity="success"
            outlined
          />
        </div>
        <Button
          label="返回题目"
          severity="secondary"
          text
          @click="showStatusDialog = false"
          class="w-full"
        />
      </div>
    </div>
  </Dialog>
</template>

<style scoped>
.submission-code-editor :deep(.vue-codemirror),
.submission-code-editor :deep(.cm-editor) {
  height: 100%;
  min-height: 100%;
}

.submission-code-editor :deep(.cm-editor) {
  display: flex;
  flex-direction: column;
}

.submission-code-editor :deep(.cm-scroller) {
  flex: 1 1 auto;
  min-height: 0;
  overflow: auto;
}
</style>
