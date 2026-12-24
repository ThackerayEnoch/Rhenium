import { apiClient, type ApiClient } from '@/api/client';
import { computed, inject, shallowReactive, watch, type InjectionKey } from 'vue';
import type { EditorState } from '@codemirror/state';
import { ApiError, isAuthHandled } from '@/api/errors';
import type { AuthSession } from '@/features/auth/session';
import { rejectSubmissionPolicy, submissionPolicyStatus } from '@/features/policy/queries';
import { submitCode, type Language, type SubmissionStatus } from './api';

interface Draft {
  code: string;
  editorState?: EditorState;
  language?: number;
  submitting: boolean;
  result?: Pick<
    SubmissionStatus,
    | 'submit_id'
    | 'status'
    | 'queue_ahead'
    | 'time_ms'
    | 'memory_kb'
    | 'completed_cases'
    | 'passed_cases'
    | 'total_cases'
  >;
  resultOpen?: boolean;
  error?: string;
}

function submissionError(error: unknown) {
  if (!(error instanceof ApiError) || error.status >= 500) {
    return '暂时无法确认提交结果，请先查看提交记录。';
  }
  if (error.serverMessage) return error.serverMessage;
  switch (error.code) {
    case 'SUBMISSION_CODE_TOO_LONG':
      return '代码不能超过 65,536 字节。';
    case 'SUBMISSION_LANGUAGE_UNSUPPORTED':
      return '该题目不支持此语言。';
    case 'PROBLEM_TESTCASE_MISSING':
      return '该题目暂无可用测试点。';
    case 'FEATURE_DISABLED':
      return '当前暂不允许提交评测。';
    default:
      return error.message;
  }
}

export function createSubmissionWorkspace(auth: AuthSession, client: ApiClient = apiClient) {
  const drafts = shallowReactive(new Map<string, Draft>());
  const activeUser = computed(() =>
    auth.state.status === 'authenticated' ? auth.state.user?.id : undefined,
  );

  const dispose = watch(activeUser, () => drafts.clear(), { flush: 'sync' });

  function draftKey(problemId: number, contestId?: number) {
    return contestId === undefined ? String(problemId) : `${contestId}:${problemId}`;
  }

  function getDraft(problemId: number, contestId?: number) {
    return drafts.get(draftKey(problemId, contestId));
  }

  function open(problemId: number, contestId?: number) {
    if (activeUser.value === undefined) return undefined;
    const key = draftKey(problemId, contestId);
    const existing = drafts.get(key);
    if (existing) return existing;
    const draft = shallowReactive<Draft>({ code: '', submitting: false });
    drafts.set(key, draft);
    return draft;
  }

  async function submit(
    problemId: number,
    languages: readonly Pick<Language, 'id'>[],
    contestId?: number,
  ) {
    const key = draftKey(problemId, contestId);
    const draft = drafts.get(key);
    const policyStatus = submissionPolicyStatus(auth);
    if (!draft || activeUser.value === undefined || draft.submitting || policyStatus !== 'open') {
      if (draft && policyStatus === 'closed') draft.error = '当前暂不允许提交评测。';
      if (draft && policyStatus === 'failed') draft.error = '暂时无法读取提交设置，请重试。';
      return;
    }
    const language = languages.find((choice) => choice.id === draft.language);
    if (!language || !draft.code.trim() || draft.code.includes('\0')) {
      draft.error = '请选择语言并输入有效源代码。';
      return;
    }
    if (new TextEncoder().encode(draft.code).byteLength > 65_536) {
      draft.error = '代码不能超过 65,536 字节。';
      return;
    }
    draft.submitting = true;
    draft.error = undefined;
    try {
      const { submit_id, status } = await submitCode(
        {
          problem_id: problemId,
          contest_id: contestId,
          language_id: language.id,
          code: draft.code,
        },
        client,
      );
      if (drafts.get(key) !== draft) return;
      draft.result = undefined;
      draft.resultOpen = false;
      draft.result = { submit_id, status };
      draft.resultOpen = true;
    } catch (error) {
      if (drafts.get(key) !== draft || isAuthHandled(error)) return;
      if (error instanceof ApiError && error.status === 403 && error.code === 'FEATURE_DISABLED') {
        void rejectSubmissionPolicy(auth, client);
      }
      draft.error = submissionError(error);
    } finally {
      draft.submitting = false;
    }
  }

  return { activeUser, getDraft, open, submit, dispose };
}

export const submissionWorkspaceKey: InjectionKey<ReturnType<typeof createSubmissionWorkspace>> =
  Symbol('submissionWorkspace');

export function useSubmissionWorkspace() {
  const workspace = inject(submissionWorkspaceKey);
  if (!workspace) throw new Error('Missing submission workspace');
  return workspace;
}
