import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, onScopeDispose, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import { ApiError, apiErrorMessage, isAuthHandled } from '@/api/errors';
import { useAuthSession } from '@/features/auth/injection';
import { getLineup } from '@/features/contests/api';
import { getProblem } from '@/features/problems/api';
import { getPublicProfile } from '@/features/portal/api';
import { getSubmission, type SubmissionDetail } from './api';
import { isJudging, positiveId, useSubmissionPolling } from './progress';

export function useSubmissionDetail() {
  const client = useApiClient();
  const route = useRoute();
  const notify = useNotify();
  const auth = useAuthSession();
  const submission = ref<SubmissionDetail>();
  const problem = ref<{ title: string; contestSequence?: number }>();
  const nickname = ref<string>();
  const loading = ref(true);
  const failure = ref<'not-found' | 'forbidden' | 'failed'>();
  const submissionId = computed(() => positiveId(route.params.submissionId));
  const ids = computed(() =>
    submission.value && isJudging(submission.value.status) ? [submission.value.submit_id] : [],
  );
  let version = 0;
  let labelVersion = 0;

  function showError(reason: unknown) {
    if (isAuthHandled(reason)) return;
    labelVersion += 1;
    if (reason instanceof ApiError && [401, 403].includes(reason.status)) {
      failure.value = 'forbidden';
    } else if (reason instanceof ApiError && reason.status === 404) {
      failure.value = 'not-found';
    } else {
      failure.value = 'failed';
    }
    const messages = {
      forbidden: '您没有权限查看此记录。',
      'not-found': '提交记录不存在。',
      failed: '提交记录暂时无法加载。',
    };
    notify.error(apiErrorMessage(reason, messages[failure.value]));
    submission.value = undefined;
    problem.value = undefined;
    nickname.value = undefined;
  }

  const poll = useSubmissionPolling(
    ids,
    (progress) => {
      if (!submission.value || progress.submit_id !== submission.value.submit_id) return;
      submission.value.status = progress.status;
      if (!isJudging(progress.status)) void reload(false);
    },
    1000,
    (error) => {
      if (error instanceof ApiError && [401, 403, 404].includes(error.status)) showError(error);
      else notify.error(apiErrorMessage(error, '评测状态暂时无法获取，请重试。'));
    },
  );

  async function reload(clear = true) {
    const request = ++version;
    poll.stop();
    if (clear) {
      labelVersion += 1;
      submission.value = undefined;
      problem.value = undefined;
      nickname.value = undefined;
      loading.value = true;
    }
    failure.value = undefined;
    try {
      const id = submissionId.value;
      if (!id) {
        failure.value = 'not-found';
        notify.error('提交记录不存在。');
        return;
      }
      const record = await getSubmission(id, client);
      if (request !== version) return;
      submission.value = record;
      poll.retry();
      if (clear) void loadLabels(record, labelVersion);
    } catch (reason) {
      if (request === version) showError(reason);
    } finally {
      if (request === version) loading.value = false;
    }
  }

  async function loadLabels(record: SubmissionDetail, request: number) {
    const problemRequest =
      record.contest_id == null
        ? getProblem(record.problem_id, client)
        : getLineup(record.contest_id, client).then((rows) => {
            const row = rows.find(({ problem_id }) => problem_id === record.problem_id);
            return row ? { title: row.title, contestSequence: row.display_seq } : undefined;
          });
    const [problemResult, userResult] = await Promise.allSettled([
      problemRequest,
      getPublicProfile(record.user_id, client),
    ]);
    if (request !== labelVersion || submission.value?.submit_id !== record.submit_id) return;
    if (problemResult.status === 'fulfilled') problem.value = problemResult.value;
    if (userResult.status === 'fulfilled') nickname.value = userResult.value.nickname;
  }

  watch([submissionId, () => auth.state.user?.id], () => void reload(), { immediate: true });
  onScopeDispose(() => {
    version += 1;
    labelVersion += 1;
  });

  return {
    submission,
    problem,
    nickname,
    loading,
    failure,
    reload,
    pollFailed: poll.error,
    retryProgress: poll.retry,
  };
}
