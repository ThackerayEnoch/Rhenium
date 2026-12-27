import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, ref, watch } from 'vue';
import { ApiError, isAuthHandled } from '@/api/errors';
import type { components } from '@/api/generated/schema';
import { getLineup } from '@/features/contests/api';
import { listProblems } from '@/features/problems/api';
import { positiveId } from '@/features/submissions/progress';
import { sequenceLabel } from '@/themes/classic/pages/contests/presentation';
import { listStuckSubmissions } from './monitorApi';
import {
  getAdminProblem,
  getRejudgeContest,
  listAdminProblems,
  requestRejudge,
  searchRejudgeContests,
  type RejudgeScope,
} from './problemApi';
import { useAdminAction, useAdminActor, useAdminQuery } from './requests';

export interface RejudgeProblemOption {
  id: number;
  display_id?: string | null;
  title: string;
  label: string;
}

function formatProblemOption(item: {
  id: number;
  display_id?: string | null;
  title: string;
}): RejudgeProblemOption {
  const display = item.display_id?.trim();
  const displaySuffix = display && display !== String(item.id) ? ` · 展示ID ${display}` : '';
  return {
    id: item.id,
    display_id: item.display_id,
    title: item.title,
    label: `#${item.id}${displaySuffix} ${item.title}`,
  };
}

export function useRejudge() {
  const client = useApiClient();
  const { permits } = useAdminActor();
  const mayManageContests = computed(
    () => permits('contest:update') || permits('contest:update:all'),
  );
  const mayIncludeContest = computed(() => permits('contest:update:all'));
  const mayRejudgeStuck = computed(
    () => permits('problem:update:all') && permits('contest:update:all'),
  );
  const mayViewMonitor = computed(() => permits('monitor:view'));
  const mayViewAllProblems = computed(() => permits('problem:view:all'));
  const selectedContest = ref<number>();
  const selectedProblemContest = ref<number>();
  const selectedProblem = ref<number>();
  const selectedStandaloneProblem = ref<number>();
  const contestKeyword = ref('');
  const problemContestKeyword = ref('');
  const standaloneProblemKeyword = ref('');
  const submitId = ref('');
  const problemId = ref('');
  const includeContest = ref(false);
  const stuckThresholdSecs = ref(300);
  const stuckSubmissions = useAdminQuery(() =>
    mayViewMonitor.value
      ? listStuckSubmissions(stuckThresholdSecs.value, client)
      : Promise.resolve([]),
  );
  const standaloneProblems = useAdminQuery<RejudgeProblemOption[]>(async () => {
    const keyword = standaloneProblemKeyword.value || undefined;
    const page = mayViewAllProblems.value
      ? await listAdminProblems({ page: 1, page_size: 50, keyword }, client)
      : await listProblems({ page: 1, page_size: 50, keyword }, client);
    const items = page.items.map(formatProblemOption);
    const numericId = keyword ? positiveId(keyword) : undefined;
    if (numericId && !items.some((item) => item.id === numericId) && mayViewAllProblems.value) {
      try {
        const direct = await getAdminProblem(numericId, client);
        items.unshift(formatProblemOption(direct));
      } catch (error) {
        if (isAuthHandled(error)) throw error;
      }
    }
    return items;
  });
  const rememberedProblems = new Map<number, RejudgeProblemOption>();
  watch(selectedStandaloneProblem, (id) => {
    if (!id) return;
    const found = standaloneProblems.data.value?.find((item) => item.id === id);
    if (found) rememberedProblems.set(id, found);
  });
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
    return detail.problems.map((entry) => {
      const name =
        lineup.find((problem) => problem.problem_id === entry.problem_id)?.title ??
        String(entry.problem_id);
      return {
        ...entry,
        title: `${sequenceLabel(entry.display_seq)}. ${name} (#${entry.problem_id})`,
      };
    });
  });
  const action = useAdminAction();
  const notify = useNotify();
  const result = ref<{ scope: RejudgeScope; outcome: components['schemas']['RejudgeResponse'] }>();
  const submission = computed(() => positiveId(submitId.value.trim()));
  const problem = computed(
    () => selectedStandaloneProblem.value ?? positiveId(problemId.value.trim()),
  );
  const standaloneProblemOptions = computed(() => {
    const items = standaloneProblems.data.value ?? [];
    const currentId = selectedStandaloneProblem.value;
    const remembered = currentId ? rememberedProblems.get(currentId) : undefined;
    if (!remembered || items.some((item) => item.id === currentId)) return items;
    return [remembered, ...items];
  });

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
      if (outcome.total_count === 0) {
        if (scope.scope === 'stuck') {
          notify.info('当前没有卡住的提交。');
        } else if (scope.scope === 'problem' && !scope.include_contest) {
          notify.info(
            mayIncludeContest.value
              ? '该题目暂无练习提交可重判；如需重判竞赛提交，请勾选「包括竞赛提交」。'
              : '该题目暂无练习提交可重判；如需重判竞赛提交，请联系具备全局竞赛管理权限的管理员处理。',
          );
        } else {
          notify.info('当前范围内没有需要重判的提交。');
        }
      } else {
        const message = `影响提交 ${outcome.total_count} 条，派发失败 ${outcome.failed_count} 条。`;
        if (outcome.failed_count) notify.warn(message);
        else notify.success(message);
      }
      if (scope.scope === 'stuck' && mayViewMonitor.value) {
        void stuckSubmissions.load();
      }
    });
  }

  watch(stuckThresholdSecs, () => {
    if (mayViewMonitor.value) void stuckSubmissions.load();
  });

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
  void standaloneProblems.load();
  if (mayViewMonitor.value) {
    void stuckSubmissions.load();
  }

  return {
    mayManageContests,
    mayIncludeContest,
    mayRejudgeStuck,
    mayViewMonitor,
    selectedContest,
    selectedProblemContest,
    selectedProblem,
    selectedStandaloneProblem,
    submitId,
    problemId,
    submission,
    problem,
    includeContest,
    stuckThresholdSecs,
    stuckSubmissions,
    standaloneProblems,
    standaloneProblemOptions,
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
    filterStandaloneProblems: (keyword: string) => {
      standaloneProblemKeyword.value = keyword.trim();
      return standaloneProblems.load();
    },
  };
}
