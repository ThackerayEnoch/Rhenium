import { computed, ref, watch, type Ref } from 'vue';
import { ApiError } from '@/api/errors';

import { listAdminProblems } from './problemApi';
import { getLineup } from '@/features/contests/api';
import { listProblems, listProblemTags } from '@/features/problems/api';
import { listLanguages } from '@/features/submissions/api';
import {
  addContestParticipants,
  createAdminContest,
  getAdminContest,
  getContestStatistics,
  listAdminContests,
  listContestParticipants,
  removeContestParticipant,
  replaceContestCollaborators,
  resolveContestUsers,
  updateAdminContest,
  uploadContestImage,
  type AdminContest,
  type AdminContestDetail,
  type AdminContestQuery,
  type ContestCreate,
  type ContestRosterUser,
  type ContestWrite,
} from './contestApi';
import { useAdminAction, useAdminActor, useAdminError, useAdminQuery } from './requests';

export function useAdminContestList() {
  const actor = useAdminActor();
  const scope = ref<AdminContestQuery['scope']>('mine');
  const keyword = ref('');
  const submittedKeyword = ref('');
  const page = ref(1);
  const pageSize = 20;
  const filters = computed<AdminContestQuery>(() => ({
    page: page.value,
    page_size: pageSize,
    keyword: submittedKeyword.value || undefined,
    scope: scope.value,
  }));
  const rows = useAdminQuery(async () => listAdminContests(filters.value));
  const action = useAdminAction();
  const canCreate = computed(() => actor.permits('contest:create'));
  const canViewAll = computed(() => actor.permits('contest:view:all'));
  const canWrite = computed(
    () => actor.permits('contest:update') || actor.permits('contest:update:all'),
  );

  watch(scope, () => {
    page.value = 1;
    void rows.load();
  });
  void rows.load();

  function search() {
    submittedKeyword.value = keyword.value.trim();
    if (scope.value === 'all') return setPage(1);
    scope.value = 'all';
  }

  async function setPage(nextPage: number) {
    page.value = nextPage;
    await rows.load();
  }

  async function toggleVisibility(row: AdminContest, visible: boolean) {
    if (action.busy.value || !row.can_edit_core) return;
    const completed = await action.run(async () => {
      const current = await getAdminContest(row.id);
      if (!current.can_edit_core) throw new ApiError(403, 'PERM_RESOURCE_OWNERSHIP_REQUIRED');
      const body: ContestWrite = {
        access_mode: current.access_mode,
        code_share: current.code_share,
        description: current.description,
        end_time: current.end_time,
        hide_admin_in_rank: current.hide_admin_in_rank,
        is_visible: visible,
        language_ids: current.language_ids,
        open_case_result: current.open_case_result,
        problems: current.problems,
        start_time: current.start_time,
        title: current.title,
      };
      await updateAdminContest(row.id, body);
    });
    await rows.load();
    return completed;
  }

  return {
    canCreate,
    canViewAll,
    canWrite,
    scope,
    keyword,
    page,
    pageSize,
    rows,
    action,
    search,
    setPage,
    toggleVisibility,
  };
}

export function useAdminContestForm(contestId?: number, copyFrom?: number) {
  const actor = useAdminActor();
  const detail = ref<AdminContestDetail>();
  let savedCore = '';
  const loading = ref(false);
  const error = ref('');
  const errorMessage = useAdminError();
  const title = ref('');
  const description = ref('');
  const hour = new Date();
  hour.setMinutes(0, 0, 0);
  const startTime = ref<Date | null>(new Date(hour));
  const endTime = ref<Date | null>(new Date(hour));
  const accessMode = ref<ContestWrite['access_mode']>('public');
  const password = ref('');
  const visible = ref(true);
  const hideAdmin = ref(true);
  const languageIds = ref<number[]>([]);
  const lineup = ref<ContestWrite['problems']>([]);
  const collaboratorIds = ref<number[]>([]);
  const collaboratorOptions = ref<ContestRosterUser[]>([]);
  const collaboratorInput = ref('');
  const collaboratorUnmatched = ref<string[]>([]);
  const resolvingCollaborators = useAdminAction();
  const problemTitles = ref(new Map<number, string>());
  const sourceId = contestId ?? copyFrom;
  const lineupTitles = useAdminQuery(() =>
    sourceId === undefined ? Promise.resolve([]) : getLineup(sourceId),
  );
  const participantOptions = ref<ContestRosterUser[]>([]);
  const participantIds = ref<number[]>([]);
  const rosterLoaded = ref(false);
  const saved = ref('');
  const createdId = ref<number>();
  const participants = ref<ContestRosterUser[]>([]);
  const participantInput = ref('');
  const unmatched = ref<string[]>([]);
  const languages = useAdminQuery(listLanguages);
  const action = useAdminAction();
  const resolving = useAdminAction();
  const upload = useAdminAction();
  const mayCreate = computed(() => actor.permits('contest:create'));
  const canEditCore = computed(() =>
    contestId === undefined ? mayCreate.value : detail.value?.can_edit_core === true,
  );
  const canManage = computed(() =>
    contestId === undefined
      ? mayCreate.value
      : detail.value?.can_manage === true &&
        (actor.permits('contest:update') || actor.permits('contest:update:all')),
  );

  function resetParticipants() {
    participantOptions.value = [...participants.value];
    participantIds.value = participants.value.map((user) => user.user_id);
    participantInput.value = '';
    unmatched.value = [];
  }

  async function load() {
    loading.value = true;
    error.value = '';
    try {
      await languages.load();
      if (sourceId !== undefined) {
        const current = await getAdminContest(sourceId);
        detail.value = current;
        title.value = current.title;
        description.value = current.description ?? '';
        startTime.value = new Date(current.start_time);
        endTime.value = new Date(current.end_time);
        accessMode.value = current.access_mode;
        visible.value = current.is_visible;
        hideAdmin.value = current.hide_admin_in_rank;
        languageIds.value = [...current.language_ids];
        lineup.value = current.problems.map((entry) => ({ ...entry }));
        collaboratorOptions.value = current.collaborators;
        collaboratorIds.value = current.collaborators.map((item) => item.user_id);
        if (current.can_manage && (contestId === undefined || canManage.value)) {
          rosterLoaded.value = false;
          participants.value = await listContestParticipants(current.id);
          rosterLoaded.value = true;
          resetParticipants();
        }
      } else if (languages.data.value) {
        languageIds.value = languages.data.value.map((language) => language.id);
      }
    } catch (reason) {
      error.value = errorMessage(reason);
    } finally {
      loading.value = false;
    }
  }

  async function resolveParticipants() {
    const values = [...new Set(participantInput.value.split(/[\s,，;；]+/).filter(Boolean))];
    if (!canManage.value || !values.length) return;
    await resolving.run(async () => {
      const result = await resolveContestUsers({
        usernames: values.filter((value) => !/^\d+$/.test(value)),
        student_nos: values.filter((value) => /^\d+$/.test(value)),
      });
      const unmatchedNames = result.unmatched_usernames;
      const alternate = unmatchedNames.filter((value) => value.length <= 32);
      const missed = unmatchedNames.filter((value) => value.length > 32);
      let matches = result.matched;
      if (result.unmatched_student_nos.length || alternate.length) {
        const extra = await resolveContestUsers({
          usernames: result.unmatched_student_nos,
          student_nos: alternate,
        });
        matches = [...matches, ...extra.matched];
        missed.push(...extra.unmatched_usernames, ...extra.unmatched_student_nos);
      }
      const options = new Map(participantOptions.value.map((user) => [user.user_id, user]));
      for (const user of matches) options.set(user.user_id, user);
      participantOptions.value = [...options.values()];
      participantIds.value = [
        ...new Set([...participantIds.value, ...matches.map((user) => user.user_id)]),
      ];
      unmatched.value = missed;
    });
  }

  async function resolveCollaborators() {
    const identifier = collaboratorInput.value.trim();
    if (!canEditCore.value || !identifier) return;
    await resolvingCollaborators.run(async () => {
      const result = await resolveContestUsers({
        usernames: [identifier],
        student_nos: identifier.length <= 32 ? [identifier] : [],
      });
      let matches = result.matched;
      let unmatched = [...result.unmatched_usernames, ...result.unmatched_student_nos];
      if (!matches.length && unmatched.length) {
        const fallback = await resolveContestUsers({
          usernames: unmatched.filter((value) => /^\d+$/.test(value)),
          student_nos: unmatched.filter((value) => !/^\d+$/.test(value)),
        });
        matches = fallback.matched;
        unmatched = [...fallback.unmatched_usernames, ...fallback.unmatched_student_nos];
      }
      const options = new Map(collaboratorOptions.value.map((user) => [user.user_id, user]));
      for (const user of matches) options.set(user.user_id, user);
      collaboratorOptions.value = [...options.values()];
      collaboratorUnmatched.value = unmatched;
    });
  }

  function problemTitle(problemId: number) {
    return (
      problemTitles.value.get(problemId) ??
      lineupTitles.data.value?.find((problem) => problem.problem_id === problemId)?.title ??
      ''
    );
  }

  function setProblems(problems: { id: number; title: string }[]) {
    const selected = new Set(problems.map((problem) => problem.id));
    const existing = new Set(lineup.value.map((problem) => problem.problem_id));
    const retained = lineup.value
      .filter((problem) => selected.has(problem.problem_id))
      .sort((left, right) => left.display_seq - right.display_seq);
    const added = problems.filter((problem) => !existing.has(problem.id));
    for (const problem of added) problemTitles.value.set(problem.id, problem.title);
    lineup.value = [...retained, ...added.map((problem) => ({ problem_id: problem.id }))].map(
      (problem, display_seq) => ({ ...problem, display_seq }),
    );
  }

  function validateLineup() {
    const sequences = new Set(lineup.value.map((item) => item.display_seq));
    if (lineup.value.length < 1 || lineup.value.length > 52) return '比赛需选择 1 至 52 道题目。';
    for (let seq = 0; seq < lineup.value.length; seq += 1) {
      if (!sequences.has(seq)) return '比赛题号须从 0 连续排列，且不能重复。';
    }
    return '';
  }

  function removeProblem(problemId: number) {
    const removed = lineup.value.find((item) => item.problem_id === problemId);
    if (!removed) return;
    lineup.value = lineup.value.filter((item) => item !== removed);
    for (const item of lineup.value) {
      if (item.display_seq > removed.display_seq) item.display_seq -= 1;
    }
  }

  async function save() {
    if (
      action.busy.value ||
      resolving.busy.value ||
      resolvingCollaborators.busy.value ||
      upload.busy.value ||
      loading.value ||
      (!canEditCore.value && !canManage.value)
    )
      return false;
    saved.value = '';
    const start = startTime.value;
    const end = endTime.value;
    if (canEditCore.value) {
      const lineupError = validateLineup();
      if (lineupError) {
        action.error.value = lineupError;
        return false;
      }
    }
    if (canEditCore.value && (!start || !end || start >= end)) {
      action.error.value = '比赛结束时间必须晚于开始时间。';
      return false;
    }
    if (
      canEditCore.value &&
      accessMode.value === 'protected' &&
      (contestId === undefined || !detail.value?.has_password) &&
      !password.value.trim()
    ) {
      action.error.value = '保护比赛必须设置密码。';
      return false;
    }
    const selected = new Set(participantIds.value);
    const original = new Set(participants.value.map((user) => user.user_id));
    const additions = [...selected].filter((id) => !original.has(id));
    const removals = [...original].filter((id) => !selected.has(id));
    const confirmed: string[] = [];
    const completed = await action.run(async () => {
      if (canEditCore.value && start && end) {
        const body: ContestWrite = {
          access_mode: accessMode.value,
          code_share: detail.value?.code_share ?? false,
          description: description.value,
          end_time: end.toISOString(),
          hide_admin_in_rank: hideAdmin.value,
          is_visible: visible.value,
          language_ids: [...languageIds.value],
          open_case_result: detail.value?.open_case_result ?? false,
          password: accessMode.value === 'protected' && password.value ? password.value : undefined,
          problems: lineup.value.map((problem) => ({ ...problem })),
          start_time: start.toISOString(),
          title: title.value.trim(),
        };
        if (contestId === undefined) {
          const request: ContestCreate = {
            ...body,
            collaborator_ids: collaboratorIds.value,
            participant_ids: accessMode.value === 'public' ? [] : [...selected],
          };
          createdId.value = (await createAdminContest(request)).id;
          return;
        }

        const withoutPassword = JSON.stringify({ ...body, password: undefined });
        if (body.password || withoutPassword !== savedCore) {
          const latest = await getAdminContest(contestId);
          if (!latest.can_edit_core) throw new ApiError(403, 'PERM_RESOURCE_OWNERSHIP_REQUIRED');
          await updateAdminContest(contestId, {
            ...body,
            code_share: latest.code_share,
            open_case_result: latest.open_case_result,
          });
          savedCore = withoutPassword;
          confirmed.push('比赛设置已保存');
          password.value = '';
        }
        const previousCollaborators = new Set(
          detail.value?.collaborators.map((user) => user.user_id),
        );
        const nextCollaborators = [...collaboratorIds.value];
        if (
          previousCollaborators.size !== nextCollaborators.length ||
          nextCollaborators.some((id) => !previousCollaborators.has(id))
        ) {
          await replaceContestCollaborators(contestId, nextCollaborators);
          if (detail.value)
            detail.value.collaborators = collaboratorOptions.value.filter((user) =>
              nextCollaborators.includes(user.user_id),
            );
          confirmed.push('协助用户已保存');
        }
      }
      if (
        contestId === undefined ||
        !canManage.value ||
        !rosterLoaded.value ||
        (!additions.length && !removals.length)
      )
        return;
      const current = new Set(
        (await listContestParticipants(contestId)).map((user) => user.user_id),
      );
      const pendingAdditions = additions.filter((id) => !current.has(id));
      if (pendingAdditions.length) {
        await addContestParticipants(contestId, pendingAdditions);
        confirmed.push(`已添加 ${pendingAdditions.length} 名参赛者`);
      }
      for (const id of removals) {
        if (!current.has(id)) continue;
        await removeContestParticipant(contestId, id);
        confirmed.push(`已移除参赛者 ${id}`);
      }
    });
    if (confirmed.length) saved.value = confirmed.join('。') + '。';
    if (contestId !== undefined && completed) await load();
    return completed;
  }

  async function uploadImages(files: File[], callback: (urls: string[]) => void) {
    if (!canEditCore.value) return;
    const urls: string[] = [];
    await upload.run(async () => {
      for (const file of files) {
        const { url } = await uploadContestImage(file);
        if (!/^\/api\/uploads\/contest\/[A-Za-z0-9_-]+\.(?:jpe?g|png|gif|webp)$/i.test(url)) {
          throw new Error('Unexpected contest image URL');
        }
        urls.push(url);
      }
    });
    callback(urls);
  }

  void load();
  return {
    detail,
    createdId,
    loading,
    error,
    title,
    description,
    startTime,
    endTime,
    accessMode,
    password,
    visible,
    hideAdmin,
    languageIds,
    lineup,
    collaboratorIds,
    collaboratorOptions,
    collaboratorInput,
    resolvingCollaborators,
    collaboratorUnmatched,
    resolveCollaborators,
    problemTitle,
    setProblems,
    validateLineup,
    removeProblem,
    loadLineupTitles: lineupTitles.load,
    participantOptions,
    participantIds,
    rosterLoaded,
    resetParticipants,
    saved,
    participantInput,
    unmatched,
    languages,
    action,
    canEditCore,
    canManage,
    resolveParticipants,
    resolving,
    upload,
    uploadImages,
    load,
    save,
  };
}

export function useAdminContestProblemSearch() {
  const actor = useAdminActor();
  const keyword = ref('');
  const tagId = ref<number>();
  const own = ref(false);
  const page = ref(1);
  const pageSize = 20;
  const canSearchOwn = computed(() => actor.permits('problem:view:all'));
  const submittedKeyword = ref('');
  const rows = useAdminQuery(async () => {
    const query = {
      page: page.value,
      page_size: pageSize,
      keyword: submittedKeyword.value || undefined,
      tag_id: tagId.value ?? undefined,
    };
    return canSearchOwn.value
      ? listAdminProblems({ ...query, created_by: own.value ? actor.user.value?.id : undefined })
      : listProblems(query);
  });
  const tags = useAdminQuery(() => listProblemTags());

  watch([tagId, own], () => {
    page.value = 1;
    void rows.load();
  });
  return {
    keyword,
    tagId,
    own,
    canSearchOwn,
    page,
    pageSize,
    rows,
    tags,
    setPage: async (nextPage: number) => {
      page.value = nextPage;
      await rows.load();
    },
    search: () => {
      submittedKeyword.value = keyword.value.trim();
      page.value = 1;
      return rows.load();
    },
    reload: () => {
      void rows.load();
      void tags.load();
    },
  };
}

export function useAdminContestStatistics(id: Ref<number | undefined>) {
  const statistics = useAdminQuery(() => {
    if (id.value === undefined) throw new ApiError(404, 'CONTEST_NOT_FOUND');
    return getContestStatistics(id.value);
  });
  watch(
    id,
    () => {
      statistics.clear();
      void statistics.load();
    },
    { immediate: true },
  );
  return statistics;
}
