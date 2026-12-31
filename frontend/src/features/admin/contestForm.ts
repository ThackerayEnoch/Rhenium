import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, ref, watch } from 'vue';
import { ApiError, isAuthHandled } from '@/api/errors';
import { defaultAllowedLanguageIds } from '@/features/problems/languages';
import { listLanguages } from '@/features/submissions/api';
import {
  addContestParticipants,
  createAdminContest,
  getAdminContest,
  listContestParticipants,
  removeContestParticipant,
  replaceContestCollaborators,
  resolveContestUsers,
  updateAdminContest,
  uploadContestImage,
  type AdminContestDetail,
  type ContestCreate,
  type ContestRosterUser,
  type ContestWrite,
} from './contestApi';
import { useContestLineup } from './contestLineup';
import { useAdminAction, useAdminActor, useAdminError, useAdminQuery } from './requests';

type DateField = 'start' | 'end';
type SaveField =
  | DateField
  | 'title'
  | 'lineup'
  | 'languages'
  | 'password'
  | 'collaborators'
  | 'roster';
type SaveIssue = { field: SaveField; message: string };

function parseLocalDate(value: string) {
  const match = /^(\d{4})\/(\d{2})\/(\d{2}) (\d{2}):(\d{2})$/.exec(value.trim());
  if (!match) return null;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const hour = Number(match[4]);
  const minute = Number(match[5]);
  const date = new Date(0);
  date.setFullYear(year, month - 1, day);
  date.setHours(hour, minute, 0, 0);
  // Round-trip the local fields to reject overflow and nonexistent DST times.
  return date.getFullYear() === year &&
    date.getMonth() === month - 1 &&
    date.getDate() === day &&
    date.getHours() === hour &&
    date.getMinutes() === minute
    ? date
    : null;
}

export function useAdminContestForm(contestId?: number, copyFrom?: number) {
  const client = useApiClient();
  const actor = useAdminActor();
  const sourceId = contestId ?? copyFrom;
  const lineup = useContestLineup(sourceId);
  const saveField = ref<SaveField>();
  const detail = ref<AdminContestDetail>();
  let savedCore = '';
  const loading = ref(false);
  const error = ref('');
  const errorMessage = useAdminError();
  const notify = useNotify();
  const title = ref('');
  const description = ref('');
  const hour = new Date();
  hour.setMinutes(0, 0, 0);
  const startTime = ref<Date | null>(sourceId === undefined ? hour : null);
  const endTime = ref<Date | null>(
    sourceId === undefined ? new Date(hour.getTime() + 2 * 60 * 60 * 1000) : null,
  );
  const invalidDateText = ref({ start: false, end: false });
  function changeDateText(field: DateField, value: string) {
    const date = parseLocalDate(value);
    invalidDateText.value[field] = !date;
    if (date) (field === 'start' ? startTime : endTime).value = date;
  }

  const scheduleIssue = computed<SaveIssue | undefined>(() => {
    const start = startTime.value;
    const end = endTime.value;
    if (invalidDateText.value.start || !start || !Number.isFinite(start.getTime())) {
      return { field: 'start', message: '请输入有效的比赛开始时间。' };
    }
    if (invalidDateText.value.end || !end || !Number.isFinite(end.getTime())) {
      return { field: 'end', message: '请输入有效的比赛结束时间。' };
    }
    if (start >= end) return { field: 'end', message: '比赛结束时间必须晚于开始时间。' };
  });
  const accessMode = ref<ContestWrite['access_mode']>('public');
  const password = ref('');
  const changingPassword = ref(false);
  const hasSavedPassword = computed(
    () => contestId !== undefined && detail.value?.has_password === true,
  );
  const passwordInputVisible = computed(
    () => accessMode.value === 'protected' && (!hasSavedPassword.value || changingPassword.value),
  );
  const visible = ref(true);

  function startPasswordChange() {
    if (!canEditCore.value) return;
    changingPassword.value = true;
    password.value = '';
  }

  function cancelPasswordChange() {
    changingPassword.value = false;
    password.value = '';
  }

  watch(accessMode, (mode) => {
    if (mode !== 'protected') {
      changingPassword.value = false;
      password.value = '';
    }
  });
  const hideAdmin = ref(true);
  const languageIds = ref<number[]>([]);
  const collaboratorIds = ref<number[]>([]);
  const collaboratorOptions = ref<ContestRosterUser[]>([]);
  const collaboratorInput = ref('');
  const collaboratorUnmatched = ref<string[]>([]);
  const resolvingCollaborators = useAdminAction();
  const participantOptions = ref<ContestRosterUser[]>([]);
  const participantIds = ref<number[]>([]);
  const participantFilter = ref('');
  const filteredParticipants = computed(() => {
    const keyword = participantFilter.value.trim().toLowerCase();
    if (!keyword) return participantOptions.value;
    return participantOptions.value.filter(
      (user) =>
        user.username.toLowerCase().includes(keyword) ||
        user.nickname.toLowerCase().includes(keyword) ||
        (user.student_no?.toLowerCase().includes(keyword) ?? false),
    );
  });
  const rosterLoaded = ref(false);
  const saved = ref('');
  const createdId = ref<number>();
  const participants = ref<ContestRosterUser[]>([]);
  const participantInput = ref('');
  const unmatched = ref<string[]>([]);
  const languages = useAdminQuery(() => listLanguages(client));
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
    participantFilter.value = '';
    unmatched.value = [];
  }

  async function load() {
    loading.value = true;
    error.value = '';
    try {
      await languages.load();
      if (sourceId !== undefined) {
        const current = await getAdminContest(sourceId, client);
        detail.value = current;
        title.value = current.title;
        description.value = current.description ?? '';
        startTime.value = new Date(current.start_time);
        endTime.value = new Date(current.end_time);
        invalidDateText.value = { start: false, end: false };
        accessMode.value = current.access_mode;
        password.value = '';
        changingPassword.value = false;
        visible.value = current.is_visible;
        hideAdmin.value = current.hide_admin_in_rank;
        languageIds.value = [...current.language_ids];
        lineup.hydrate(current.problems);
        void lineup.loadTitles();
        if (contestId !== undefined) {
          savedCore = JSON.stringify({
            access_mode: current.access_mode,
            code_share: current.code_share,
            description: current.description ?? '',
            end_time: new Date(current.end_time).toISOString(),
            hide_admin_in_rank: current.hide_admin_in_rank,
            is_visible: current.is_visible,
            language_ids: [...current.language_ids],
            open_case_result: current.open_case_result,
            password: undefined,
            problems: lineup.problems.value.map((problem) => ({ ...problem })),
            start_time: new Date(current.start_time).toISOString(),
            title: current.title.trim(),
          });
        }
        collaboratorOptions.value = current.collaborators;
        collaboratorIds.value = current.collaborators.map((item) => item.user_id);
        if (current.can_manage && (contestId === undefined || canManage.value)) {
          rosterLoaded.value = false;
          participants.value = await listContestParticipants(current.id, client);
          rosterLoaded.value = true;
          resetParticipants();
        }
      } else if (languages.data.value) {
        languageIds.value = defaultAllowedLanguageIds(languages.data.value);
      }
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      error.value = errorMessage(reason);
      notify.error(error.value);
    } finally {
      loading.value = false;
    }
  }

  async function resolveParticipants() {
    const values = [...new Set(participantInput.value.split(/[\s,，;；]+/).filter(Boolean))];
    if (!canManage.value || !values.length) return;
    await resolving.run(async () => {
      const result = await resolveContestUsers(
        {
          usernames: values.filter((value) => !/^\d+$/.test(value)),
          student_nos: values.filter((value) => /^\d+$/.test(value)),
        },
        client,
      );
      const unmatchedNames = result.unmatched_usernames;
      const alternate = unmatchedNames.filter((value) => value.length <= 32);
      const missed = unmatchedNames.filter((value) => value.length > 32);
      let matches = result.matched;
      if (result.unmatched_student_nos.length || alternate.length) {
        const extra = await resolveContestUsers(
          {
            usernames: result.unmatched_student_nos,
            student_nos: alternate,
          },
          client,
        );
        matches = [...matches, ...extra.matched];
        missed.push(...extra.unmatched_usernames, ...extra.unmatched_student_nos);
      }
      const options = new Map(participantOptions.value.map((user) => [user.user_id, user]));
      for (const user of matches) options.set(user.user_id, user);
      participantOptions.value = [...options.values()];
      participantIds.value = [
        ...new Set([...participantIds.value, ...matches.map((user) => user.user_id)]),
      ];
      const uniqueMissed = [...new Set(missed)];
      unmatched.value = uniqueMissed;
      if (uniqueMissed.length) notify.warn(`未匹配到参赛用户：${uniqueMissed.join('、')}。`);
    });
  }

  async function resolveCollaborators() {
    const identifier = collaboratorInput.value.trim();
    if (!canEditCore.value || !identifier) return;
    await resolvingCollaborators.run(async () => {
      const result = await resolveContestUsers(
        {
          usernames: [identifier],
          student_nos: identifier.length <= 32 ? [identifier] : [],
        },
        client,
      );
      const activeMatches = result.matched.filter((user) => !user.is_disabled && !user.is_expired);
      const inactiveMatches = result.matched.filter((user) => user.is_disabled || user.is_expired);
      const options = new Map(collaboratorOptions.value.map((user) => [user.user_id, user]));
      for (const user of activeMatches) options.set(user.user_id, user);
      collaboratorOptions.value = [...options.values()];
      if (result.matched.length === 0) {
        collaboratorUnmatched.value = [identifier];
        notify.warn(`未匹配到协助用户：${identifier}。`);
      } else {
        collaboratorUnmatched.value = [];
        if (inactiveMatches.length > 0 && activeMatches.length === 0) {
          const labels = inactiveMatches.map((user) => {
            const reasons: string[] = [];
            if (user.is_disabled) reasons.push('已禁用');
            if (user.is_expired) reasons.push('已过期');
            return `${user.username}（${reasons.join('、')}）`;
          });
          notify.warn(`已禁用或已过期账号不能设为协助用户：${labels.join('、')}。`);
        }
      }
    });
  }

  function validateCore(): SaveIssue | undefined {
    if (!title.value.trim() || [...title.value.trim()].length > 128 || title.value.includes('\0')) {
      return { field: 'title', message: '请输入有效的标题，长度不超过 128 字。' };
    }
    if (scheduleIssue.value) return scheduleIssue.value;
    if (!languageIds.value.length || new Set(languageIds.value).size > 50) {
      return { field: 'languages', message: '请选择 1 至 50 种允许提交的语言。' };
    }
    const lineupError = lineup.validate();
    if (lineupError) return { field: 'lineup', message: lineupError };
    if (accessMode.value === 'protected') {
      if (!hasSavedPassword.value) {
        if (!password.value.trim()) {
          return { field: 'password', message: '保护比赛必须设置密码。' };
        }
      } else if (changingPassword.value && !password.value.trim()) {
        return {
          field: 'password',
          message: '请输入新的比赛密码，或点击“取消更改”保留原密码。',
        };
      }
      if (
        passwordInputVisible.value &&
        password.value &&
        (!password.value.trim() ||
          [...password.value.trim()].length > 64 ||
          [...password.value].some((char) => {
            const code = char.codePointAt(0) ?? 0;
            return code < 32 || (code >= 127 && code <= 159);
          }))
      )
        return { field: 'password', message: '请输入有效的密码，长度不超过 64 字。' };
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
    saveField.value = undefined;
    const issue = canEditCore.value ? validateCore() : undefined;
    if (issue) {
      saveField.value = issue.field;
      action.error.value = issue.message;
      notify.error(issue.message);
      return false;
    }
    saved.value = '';
    const start = startTime.value;
    const end = endTime.value;
    let failedField: SaveField | undefined;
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
          password: passwordInputVisible.value && password.value ? password.value : undefined,
          problems: lineup.problems.value.map((problem) => ({ ...problem })),
          start_time: start.toISOString(),
          title: title.value.trim(),
        };
        if (contestId === undefined) {
          const request: ContestCreate = {
            ...body,
            collaborator_ids: collaboratorIds.value,
            participant_ids: accessMode.value === 'public' ? [] : [...selected],
          };
          createdId.value = (await createAdminContest(request, client)).id;
          notify.success(`比赛已创建，编号 ${createdId.value}。`);
          return;
        }

        const withoutPassword = JSON.stringify({ ...body, password: undefined });
        if (body.password || withoutPassword !== savedCore) {
          const latest = await getAdminContest(contestId, client);
          if (!latest.can_edit_core) throw new ApiError(403, 'PERM_RESOURCE_OWNERSHIP_REQUIRED');
          await updateAdminContest(
            contestId,
            {
              ...body,
              code_share: latest.code_share,
              open_case_result: latest.open_case_result,
            },
            client,
          );
          savedCore = withoutPassword;
          if (detail.value) {
            detail.value = {
              ...detail.value,
              access_mode: body.access_mode,
              has_password:
                body.access_mode === 'protected'
                  ? Boolean(body.password || latest.has_password)
                  : false,
            };
          }
          confirmed.push('比赛设置已保存');
          password.value = '';
          changingPassword.value = false;
        }
        const previousCollaborators = new Set(
          detail.value?.collaborators.map((user) => user.user_id),
        );
        const nextCollaborators = [...collaboratorIds.value];
        if (
          previousCollaborators.size !== nextCollaborators.length ||
          nextCollaborators.some((id) => !previousCollaborators.has(id))
        ) {
          failedField = 'collaborators';
          await replaceContestCollaborators(contestId, nextCollaborators, client);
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
      failedField = 'roster';
      const current = new Set(
        (await listContestParticipants(contestId, client)).map((user) => user.user_id),
      );
      const pendingAdditions = additions.filter((id) => !current.has(id));
      if (pendingAdditions.length) {
        await addContestParticipants(contestId, pendingAdditions, client);
        confirmed.push(`已添加 ${pendingAdditions.length} 名参赛者`);
      }
      for (const id of removals) {
        if (!current.has(id)) continue;
        await removeContestParticipant(contestId, id, client);
        confirmed.push(`已移除参赛者 ${id}`);
      }
    });
    if (!completed) saveField.value = failedField;
    if (confirmed.length) {
      saved.value = confirmed.join('。') + '。';
      if (completed) notify.success(saved.value);
    }
    if (contestId !== undefined && completed) await load();
    return completed;
  }

  async function uploadImages(files: File[], callback: (urls: string[]) => void) {
    if (!canEditCore.value) return;
    const urls: string[] = [];
    await upload.run(async () => {
      for (const file of files) {
        const { url } = await uploadContestImage(file, client);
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
    invalidDateText,
    changeDateText,
    scheduleIssue,
    saveField,
    accessMode,
    password,
    changingPassword,
    hasSavedPassword,
    passwordInputVisible,
    startPasswordChange,
    cancelPasswordChange,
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
    participantOptions,
    participantIds,
    participantFilter,
    filteredParticipants,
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
