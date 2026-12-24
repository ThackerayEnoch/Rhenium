import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, onScopeDispose, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import { ApiError, apiErrorMessage, isAuthHandled } from '@/api/errors';
import { getProblem, type ProblemDetail } from './api';

export function useProblemDetails() {
  const client = useApiClient();
  const route = useRoute();
  const problem = ref<ProblemDetail | null>(null);
  const loading = ref(true);
  const notify = useNotify();
  const error = ref<'not-found' | 'forbidden' | 'failed' | null>(null);
  let requestVersion = 0;

  const problemId = computed(() => {
    const value = Number(route.params.problemId);
    return Number.isSafeInteger(value) && value > 0 ? value : null;
  });

  async function loadProblem() {
    const version = ++requestVersion;
    problem.value = null;
    error.value = null;
    loading.value = true;
    if (!problemId.value) {
      error.value = 'not-found';
      notify.error('题目不存在。');
      loading.value = false;
      return;
    }
    try {
      const result = await getProblem(problemId.value, client);
      if (version === requestVersion) problem.value = result;
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      if (version !== requestVersion) return;
      if (reason instanceof ApiError && reason.status === 403) error.value = 'forbidden';
      else if (reason instanceof ApiError && reason.status === 404) error.value = 'not-found';
      else error.value = 'failed';
      notify.error(
        apiErrorMessage(
          reason,
          error.value === 'forbidden'
            ? '您没有权限访问此题。'
            : error.value === 'not-found'
              ? '题目不存在。'
              : '题目暂时无法加载。',
        ),
      );
    } finally {
      if (version === requestVersion) loading.value = false;
    }
  }

  async function refreshCounts(id: number) {
    const version = requestVersion;
    try {
      const result = await getProblem(id, client);
      if (version === requestVersion && problem.value?.id === id) {
        problem.value.submission_count = result.submission_count;
        problem.value.ac_count = result.ac_count;
      }
    } catch {
      // Keep the last server-provided counts when refreshing fails.
    }
  }

  onScopeDispose(() => {
    requestVersion += 1;
  });

  watch(
    () => route.params.problemId,
    () => void loadProblem(),
    { immediate: true },
  );

  return { problem, loading, error, loadProblem, refreshCounts };
}
