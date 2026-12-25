import { useApiClient } from '@/api/client';
import { apiErrorMessage, isAuthHandled } from '@/api/errors';
import { useNotify } from '@/shared/notify';
import { computed, onScopeDispose, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { getLineup } from '@/features/contests/api';
import { useAuthSession } from '@/features/auth/injection';
import {
  listLanguages,
  listSubmissions,
  type Language,
  type SubmissionPage,
  type JudgeStatus,
} from './api';
import { isJudging, positiveId, useSubmissionPolling } from './progress';

const pageSize = 30;
const judgeStatuses: readonly JudgeStatus[] = [-4, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6, 7, 10];

export function useSubmissionLanguages() {
  const client = useApiClient();
  const languages = ref<Language[]>([]);
  void listLanguages(client).then(
    (result) => (languages.value = result),
    () => undefined,
  );

  function languageName(id: number) {
    return languages.value.find((language) => language.id === id)?.name ?? String(id);
  }
  return { languageName };
}

export function useSubmissionCatalog(contestId?: number) {
  const client = useApiClient();
  const route = useRoute();
  const router = useRouter();
  const auth = useAuthSession();
  const page = ref<SubmissionPage>();
  const loading = ref(true);
  const failed = ref(false);
  const notify = useNotify();
  const contestSequence = ref(new Map<number, number>());
  if (contestId !== undefined) {
    const request = computed(() => auth.state.user?.id);
    let lineupVersion = 0;
    watch(
      request,
      async () => {
        const revision = ++lineupVersion;
        contestSequence.value = new Map();
        try {
          const lineup = await getLineup(contestId, client);
          if (revision === lineupVersion)
            contestSequence.value = new Map(lineup.map((row) => [row.problem_id, row.display_seq]));
        } catch {
          // Submission rows still supply the real problem ID.
        }
      },
      { immediate: true, flush: 'sync' },
    );
    onScopeDispose(() => {
      lineupVersion += 1;
    });
  }
  const cursor = computed(() => positiveId(route.query.cursor));
  const problemId = computed(() => positiveId(route.query.problem_id));
  const pageTrail = ref<(number | null)[]>();
  const mine = computed(() => route.query.mine === 'true' && auth.state.status === 'authenticated');
  const first = computed(() => (pageTrail.value ? pageTrail.value.length * pageSize : undefined));
  const hasNext = computed(() => !!(page.value?.has_more && page.value.next_cursor != null));
  const hasPrevious = computed(() => !!pageTrail.value?.length);
  const rows = computed(() => page.value?.items ?? []);
  const statusFilter = computed(() => {
    const value = route.query.status;
    return typeof value === 'string'
      ? judgeStatuses.find((status) => String(status) === value)
      : undefined;
  });
  let version = 0;

  const ids = computed(() =>
    rows.value
      .filter(({ status }) => isJudging(status))
      .map(({ submit_id }) => submit_id)
      .reverse(),
  );
  const poll = useSubmissionPolling(
    ids,
    (status) => {
      const row = rows.value.find(({ submit_id }) => submit_id === status.submit_id);
      if (!row) return;
      if (statusFilter.value !== undefined && status.status !== statusFilter.value) {
        void reload(false);
        return;
      }
      row.status = status.status;
      if (status.time_ms != null) row.time_ms = status.time_ms;
      if (status.memory_kb != null) row.memory_kb = status.memory_kb;
    },
    1500,
  );

  async function reload(clear = false) {
    const request = ++version;
    poll.stop();
    if (clear) page.value = undefined;
    loading.value = true;
    failed.value = false;
    try {
      const result = await listSubmissions(
        {
          size: pageSize,
          cursor: cursor.value,
          contest_id: contestId,
          problem_id: problemId.value,
          user_id: positiveId(route.query.user_id),
          language_id: positiveId(route.query.language_id),
          status: statusFilter.value,
          mine: mine.value || undefined,
        },
        client,
      );
      if (request === version) {
        page.value = result;
        poll.retry();
      }
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      if (request === version) {
        failed.value = true;
        notify.error(apiErrorMessage(reason, '评测记录加载失败，请刷新重试。'));
      }
    } finally {
      if (request === version) loading.value = false;
    }
  }

  function readNavigation() {
    const trail: unknown = router.options.history.state.submissionTrail;
    pageTrail.value = !cursor.value
      ? []
      : Array.isArray(trail) && trail.every((value) => value === null || positiveId(String(value)))
        ? trail.map((value) => (value === null ? null : Number(value)))
        : undefined;
  }

  function navigate(next?: number | null, trail?: (number | null)[]) {
    void router.push({
      query: { ...route.query, cursor: next ?? undefined },
      state: { submissionTrail: trail ?? null },
    });
  }

  function goNext() {
    if (!hasNext.value) return;
    const trail = pageTrail.value;
    navigate(page.value?.next_cursor, trail && [...trail, cursor.value ?? null]);
  }

  function goPrevious() {
    if (!pageTrail.value?.length) return;
    navigate(pageTrail.value.at(-1), pageTrail.value.slice(0, -1));
  }

  function setProblemId(value: number | undefined) {
    if (contestId !== undefined) return;
    const next =
      value !== undefined && Number.isSafeInteger(value) && value > 0 ? String(value) : undefined;
    const query = { ...route.query, problem_id: next, cursor: undefined };
    void router.push({
      name: 'Submissions',
      query,
      state: { submissionTrail: null },
    });
  }

  function setMine(value: boolean) {
    const target = {
      name: contestId === undefined ? 'Submissions' : 'ContestSubmissions',
      params: contestId === undefined ? {} : { contestId },
      query: { ...route.query, mine: value ? 'true' : undefined, cursor: undefined },
    };
    if (value && auth.state.status !== 'authenticated') {
      void router.push({ name: 'Login', query: { redirect: router.resolve(target).fullPath } });
    } else {
      void router.push(target);
    }
  }

  watch(
    [() => route.fullPath, () => auth.state.user?.id],
    () => {
      if (route.name !== (contestId === undefined ? 'Submissions' : 'ContestSubmissions')) return;
      if (contestId !== undefined && positiveId(route.params.contestId) !== contestId) return;
      readNavigation();
      void reload(true);
    },
    { immediate: true },
  );
  onScopeDispose(() => {
    version += 1;
  });

  return {
    rows,
    contestSequence,
    loading,
    failed,
    cursor,
    problemId,
    setProblemId,
    first,
    mine,
    setMine,
    hasNext,
    hasPrevious,
    goFirst: () => navigate(),
    goPrevious,
    goNext,
    reload,
  };
}
