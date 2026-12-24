import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, ref, watch } from 'vue';
import { ApiError, isAuthHandled } from '@/api/errors';
import type { components } from '@/api/generated/schema';
import { getLineup } from '@/features/contests/api';
import { positiveId } from '@/features/submissions/progress';
import {
  getRejudgeContest,
  requestRejudge,
  searchRejudgeContests,
  type RejudgeScope,
} from './problemApi';
import { useAdminAction, useAdminActor, useAdminQuery } from './requests';

export function useRejudge() {
  const client = useApiClient();
  const { permits } = useAdminActor();
  const mayManageContests = computed(
    () => permits('contest:update') || permits('contest:update:all'),
  );
  const mayIncludeContest = computed(() => permits('contest:update:all'));
  const selectedContest = ref<number>();
  const selectedProblemContest = ref<number>();
  const selectedProblem = ref<number>();
  const contestKeyword = ref('');
  const problemContestKeyword = ref('');
  const submitId = ref('');
  const problemId = ref('');
  const includeContest = ref(false);
  const contests = useAdminQuery(async () =>
    (
      await searchRejudgeContests(
        contestKeyword.value || undefined,
        mayIncludeContest.value,
        client,
      )
    ).items.filter((row) => row.can_edit_core),
  );
  const problemContests = useAdminQuery(async () =>
    (
      await searchRejudgeContests(
        problemContestKeyword.value || undefined,
        mayIncludeContest.value,
        client,
      )
    ).items.filter((row) => row.can_edit_core),
  );
  const selected = new Map<number, components['schemas']['ContestListItemDto']>();
  function rememberContest(id: number, items: components['schemas']['ContestListItemDto'][] = []) {
    const item = items.find((row) => row.id === id);
    if (item) selected.set(id, item);
  }
  watch(selectedContest, (id) => {
    if (id) rememberContest(id, contests.data.value);
  });
  const problems = useAdminQuery(async () => {
    const id = selectedProblemContest.value;
    if (!id) return [];
    const [detail, lineup] = await Promise.all([
      getRejudgeContest(id, client),
      getLineup(id, client).catch((error: unknown) => {
        if (isAuthHandled(error)) throw error;
        if (error instanceof ApiError && error.status === 401) throw error;
        return [];
      }),
    ]);
    return detail.problems.map((entry) => ({
      ...entry,
      title:
        lineup.find((problem) => problem.problem_id === entry.problem_id)?.title ??
        String(entry.problem_id),
    }));
  });
  const action = useAdminAction();
  const notify = useNotify();
  const result = ref<{ scope: RejudgeScope; outcome: components['schemas']['RejudgeResponse'] }>();
  const submission = computed(() => positiveId(submitId.value.trim()));
  const problem = computed(() => positiveId(problemId.value.trim()));

  function options(
    items: components['schemas']['ContestListItemDto'][] | undefined,
    id: number | undefined,
  ) {
    const current = id && selected.get(id);
    if (!current || items?.some((item) => item.id === id)) return items ?? [];
    return [current, ...(items ?? [])];
  }

  async function run(scope: RejudgeScope) {
    if (action.busy.value) return;
    result.value = undefined;
    await action.run(async () => {
      const outcome = await requestRejudge(scope, client);
      result.value = { scope, outcome };
      const message = `影响提交 ${outcome.total_count} 条，派发失败 ${outcome.failed_count} 条。`;
      if (outcome.failed_count) notify.warn(message);
      else notify.success(message);
    });
  }

  watch(selectedProblemContest, (id) => {
    if (id) rememberContest(id, problemContests.data.value);
    selectedProblem.value = undefined;
    problems.clear();
    if (id) void problems.load();
  });

  if (mayManageContests.value) {
    void contests.load();
    void problemContests.load();
  }

  return {
    mayManageContests,
    mayIncludeContest,
    selectedContest,
    selectedProblemContest,
    selectedProblem,
    submitId,
    problemId,
    submission,
    problem,
    includeContest,
    contests,
    problemContests,
    problems,
    action,
    result,
    run,
    contestOptions: computed(() => options(contests.data.value, selectedContest.value)),
    problemContestOptions: computed(() =>
      options(problemContests.data.value, selectedProblemContest.value),
    ),
    filterContests: (keyword: string) => {
      contestKeyword.value = keyword.trim();
      return contests.load();
    },
    filterProblemContests: (keyword: string) => {
      problemContestKeyword.value = keyword.trim();
      return problemContests.load();
    },
  };
}
