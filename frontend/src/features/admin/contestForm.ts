import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, onScopeDispose, ref, watch } from 'vue';
import { ApiError, isAuthHandled } from '@/api/errors';
import { defaultAllowedLanguageIds } from '@/features/problems/languages';
import { listLanguages } from '@/features/submissions/api';
import {
  addContestParticipants,
  createAdminContest,
  getAdminContest,
  listContestParticipants,
  removeContestParticipants,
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

export interface ContestSaveOutcome {
  severity: 'warn' | 'error';
  confirmed: string[];
  issueKind: 'rejected' | 'uncertain';
  issue: string;
  skipped: string[];
}

const RESOLVE_CHUNK_SIZE = 500;
const PARTICIPANT_WRITE_CHUNK_SIZE = 1000;
const PROVABLY_REJECTED_STATUSES = new Set([400, 401, 403, 404, 405, 409, 422, 429]);

function isProvablyRejected(reason: unknown): reason is ApiError {
  return reason instanceof ApiError && PROVABLY_REJECTED_STATUSES.has(reason.status);
}

export function parseRosterIdentifiers(input: string): string[] {
  return input.split(/[\s,，;；]+/).filter(Boolean);
}

export function rosterInputSignature(input: string): string {
  return JSON.stringify(parseRosterIdentifiers(input));
}

export function isValidContestText(value: string, maxChars: number): boolean {
  const trimmed = value.trim();
  return trimmed.length > 0 && !value.includes('\0') && [...trimmed].length <= maxChars;
}

export function normalizeAsciiUsername(value: string): string | null {
  if (!isValidContestText(value, 64)) return null;
  return value.trim().replace(/[A-Z]/g, (ch) => String.fromCharCode(ch.charCodeAt(0) + 32));
}

export function normalizeStudentNo(value: string): string | null {
  if (!isValidContestText(value, 32)) return null;
  return value.trim();
}

export function matchUsersForToken(token: string, users: readonly ContestRosterUser[]): number[] {
  const usernameKey = normalizeAsciiUsername(token);
  const studentNoKey = normalizeStudentNo(token);
  const matched: number[] = [];
  for (const user of users) {
    const hitUsername =
      usernameKey !== null && normalizeAsciiUsername(user.username) === usernameKey;
    const hitStudentNo =
      studentNoKey !== null &&
      user.student_no != null &&
      normalizeStudentNo(user.student_no) === studentNoKey;
    if (hitUsername || hitStudentNo) matched.push(user.user_id);
  }
  return matched;
}

function pickVerifiedSafeIdentifier(
  user: ContestRosterUser,
  desiredSet: ReadonlySet<number>,
  verifiedMap: ReadonlyMap<string, number[]>,
): string | null {
  const candidates = [
    user.username,
    ...(user.student_no && user.student_no !== user.username ? [user.student_no] : []),
  ];
  let fallbackMulti: string | null = null;
  for (const candidate of candidates) {
    const ids = verifiedMap.get(candidate);
    if (!ids || !ids.includes(user.user_id)) continue;
    if (!ids.every((id) => desiredSet.has(id))) continue;
    if (ids.length === 1) return candidate;
    if (fallbackMulti === null) fallbackMulti = candidate;
  }
  return fallbackMulti;
}

function pickLocalSafeIdentifier(
  user: ContestRosterUser,
  desiredSet: ReadonlySet<number>,
  knownUsers: readonly ContestRosterUser[],
): string | null {
  const candidates = [
    user.username,
    ...(user.student_no && user.student_no !== user.username ? [user.student_no] : []),
  ];
  let fallbackMulti: string | null = null;
  for (const candidate of candidates) {
    const ids = matchUsersForToken(candidate, knownUsers);
    if (!ids.includes(user.user_id)) continue;
    if (!ids.every((id) => desiredSet.has(id))) continue;
    if (ids.length === 1) return candidate;
    if (fallbackMulti === null) fallbackMulti = candidate;
  }
  return fallbackMulti;
}

function candidateIdentifiersForUser(user: ContestRosterUser): string[] {
  return [
    user.username,
    ...(user.student_no && user.student_no !== user.username ? [user.student_no] : []),
  ];
}

function removeMatchingTokensFromText(
  input: string,
  shouldRemove: (token: string) => boolean,
): string {
  const nextLines: string[] = [];
  for (const line of input.split(/\r?\n/)) {
    const tokens = parseRosterIdentifiers(line);
    if (!tokens.length) continue;
    const kept = tokens.filter((token) => !shouldRemove(token));
    if (kept.length) nextLines.push(kept.join('\n'));
  }
  return nextLines.join('\n');
}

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
  const openCaseResult = ref(false);
  const languageIds = ref<number[]>([]);
  const collaboratorIds = ref<number[]>([]);
  const collaboratorOptions = ref<ContestRosterUser[]>([]);
  const collaboratorInput = ref('');
  const collaboratorUnmatched = ref<string[]>([]);
  const resolvingCollaborators = useAdminAction();
  const isEditMode = contestId !== undefined;
  const participantOptions = ref<ContestRosterUser[]>([]);
  const participantIds = ref<number[]>([]);
  const participantFilter = ref('');
  const rosterLoaded = ref(false);
  const rosterSyncTick = ref(0);
  const saved = ref('');
  const saveOutcome = ref<ContestSaveOutcome | null>(null);
  const createdId = ref<number>();
  const participants = ref<ContestRosterUser[]>([]);
  const reconcilePendingIds = new Set<number>();
  const participantInput = ref('');
  const resolvedInputSignature = ref('[]');
  const rosterRequiresResolve = ref(false);
  const verifiedTokenMap = new Map<string, number[]>();
  const unmatched = ref<string[]>([]);
  const languages = useAdminQuery(() => listLanguages(client));
  const action = useAdminAction();
  let resolveEpoch = 0;
  let checkboxEpoch = 0;
  const rosterResolving = ref(false);
  const checkboxVerifying = ref(false);
  const resolvingBusy = computed(() => rosterResolving.value || checkboxVerifying.value);
  const resolvingError = ref('');
  const inFlightSignature = ref<string | null>(null);
  const resolving = { busy: resolvingBusy, error: resolvingError };
  const resolvingSameInput = computed(
    () =>
      rosterResolving.value &&
      inFlightSignature.value !== null &&
      rosterInputSignature(participantInput.value) === inFlightSignature.value,
  );
  const pendingToggleQueue: Array<{ user: ContestRosterUser; selected: boolean }> = [];
  let drainingToggles = false;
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
  const rosterEditable = computed(
    () =>
      canManage.value &&
      (contestId !== undefined ? rosterLoaded.value : accessMode.value !== 'public'),
  );
  const rosterDirty = computed(
    () =>
      rosterEditable.value &&
      (rosterRequiresResolve.value ||
        rosterInputSignature(participantInput.value) !== resolvedInputSignature.value),
  );
  const baselineIdSet = computed(() => new Set(participants.value.map((user) => user.user_id)));
  const selectedIdSet = computed(() => new Set(participantIds.value));
  const pendingAdditions = computed(() =>
    isEditMode
      ? participantOptions.value.filter(
          (user) => selectedIdSet.value.has(user.user_id) && !baselineIdSet.value.has(user.user_id),
        )
      : [],
  );
  const pendingRemovals = computed(() =>
    isEditMode ? participants.value.filter((user) => !selectedIdSet.value.has(user.user_id)) : [],
  );
  const orderedParticipants = computed(() => {
    if (!isEditMode) return participantOptions.value;
    const additions: ContestRosterUser[] = [];
    const removals: ContestRosterUser[] = [];
    const retained: ContestRosterUser[] = [];
    for (const user of participantOptions.value) {
      const selected = selectedIdSet.value.has(user.user_id);
      const inBaseline = baselineIdSet.value.has(user.user_id);
      if (selected && !inBaseline) additions.push(user);
      else if (!selected && inBaseline) removals.push(user);
      else retained.push(user);
    }
    return [...additions, ...removals, ...retained];
  });
  const filteredParticipants = computed(() => {
    const keyword = participantFilter.value.trim().toLowerCase();
    if (!keyword) return orderedParticipants.value;
    return orderedParticipants.value.filter(
      (user) =>
        user.username.toLowerCase().includes(keyword) ||
        user.nickname.toLowerCase().includes(keyword) ||
        (user.student_no?.toLowerCase().includes(keyword) ?? false),
    );
  });

  function participantDiffStatus(userId: number): 'add' | 'remove' | 'keep' | null {
    if (!isEditMode) return null;
    const selected = selectedIdSet.value.has(userId);
    const inBaseline = baselineIdSet.value.has(userId);
    if (selected) return inBaseline ? 'keep' : 'add';
    return inBaseline ? 'remove' : null;
  }

  function cancelInFlightResolve() {
    resolveEpoch += 1;
    rosterResolving.value = false;
    inFlightSignature.value = null;
  }

  function cancelPendingCheckboxToggles() {
    const hadPending = checkboxVerifying.value || pendingToggleQueue.length > 0 || drainingToggles;
    checkboxEpoch += 1;
    pendingToggleQueue.length = 0;
    checkboxVerifying.value = false;
    drainingToggles = false;
    if (hadPending) rosterSyncTick.value += 1;
  }

  function invalidateRosterResolve() {
    cancelInFlightResolve();
    cancelPendingCheckboxToggles();
  }
  onScopeDispose(invalidateRosterResolve);

  function getKnownRosterUsers(): ContestRosterUser[] {
    const map = new Map<number, ContestRosterUser>();
    for (const user of participantOptions.value) map.set(user.user_id, user);
    for (const user of participants.value) {
      if (!map.has(user.user_id)) map.set(user.user_id, user);
    }
    return [...map.values()];
  }

  function resolveTokenIdsFallback(
    token: string,
    knownUsers: readonly ContestRosterUser[],
  ): number[] {
    return verifiedTokenMap.get(token) ?? matchUsersForToken(token, knownUsers);
  }

  async function verifyTokensWithServer(
    tokens: readonly string[],
    myCheckboxEpoch: number,
    capturedInputSig: string,
    capturedSelectedKey: string,
  ): Promise<boolean> {
    const toQuery = [
      ...new Set(
        tokens.filter((token) => isValidContestText(token, 64) && !verifiedTokenMap.has(token)),
      ),
    ];
    for (const token of tokens) {
      if (!isValidContestText(token, 64)) verifiedTokenMap.set(token, []);
    }
    if (!toQuery.length) return true;

    const results = new Map<string, number[]>();
    for (let offset = 0; offset < toQuery.length; offset += RESOLVE_CHUNK_SIZE) {
      const chunk = toQuery.slice(offset, offset + RESOLVE_CHUNK_SIZE);
      const response = await resolveContestUsers(
        {
          usernames: chunk,
          student_nos: chunk.filter((token) => isValidContestText(token, 32)),
        },
        client,
      );
      const currentSelectedKey = JSON.stringify([...participantIds.value].sort((a, b) => a - b));
      if (
        myCheckboxEpoch !== checkboxEpoch ||
        rosterInputSignature(participantInput.value) !== capturedInputSig ||
        currentSelectedKey !== capturedSelectedKey
      ) {
        return false;
      }
      for (const token of chunk) {
        results.set(token, matchUsersForToken(token, response.matched));
      }
    }
    for (const [token, ids] of results) verifiedTokenMap.set(token, ids);
    return true;
  }

  function resetParticipants() {
    if (action.busy.value) return;
    invalidateRosterResolve();
    participantOptions.value = [...participants.value];
    participantIds.value = participants.value.map((user) => user.user_id);
    participantInput.value = participants.value.map((user) => user.username).join('\n');
    const tokens = parseRosterIdentifiers(participantInput.value);
    verifiedTokenMap.clear();
    resolvedInputSignature.value = JSON.stringify(tokens);
    rosterRequiresResolve.value = false;
    participantFilter.value = '';
    unmatched.value = [];
    resolvingError.value = '';
  }

  function applyDirtyToggle(targetUser: ContestRosterUser, selected: boolean): boolean {
    cancelPendingCheckboxToggles();
    const currentSelected = new Set(participantIds.value);
    if (selected === currentSelected.has(targetUser.user_id)) return true;

    const desiredSelected = new Set(currentSelected);
    if (selected) desiredSelected.add(targetUser.user_id);
    else desiredSelected.delete(targetUser.user_id);

    const knownUsers = getKnownRosterUsers();
    const userById = new Map(knownUsers.map((user) => [user.user_id, user]));
    let nextInput = participantInput.value;

    if (!selected) {
      const removedTokenIds = new Set<number>();
      nextInput = removeMatchingTokensFromText(nextInput, (token) => {
        const ids = resolveTokenIdsFallback(token, knownUsers);
        if (!ids.includes(targetUser.user_id)) return false;
        for (const id of ids) removedTokenIds.add(id);
        return true;
      });
      const remainingTokens = parseRosterIdentifiers(nextInput);
      const coveredIds = new Set<number>();
      for (const token of remainingTokens) {
        for (const id of resolveTokenIdsFallback(token, knownUsers)) coveredIds.add(id);
      }
      const appended: string[] = [];
      for (const id of desiredSelected) {
        if (!removedTokenIds.has(id) || coveredIds.has(id)) continue;
        const user = userById.get(id);
        if (!user) continue;
        const safe = pickLocalSafeIdentifier(user, desiredSelected, knownUsers);
        if (!safe) {
          rosterSyncTick.value += 1;
          notify.warn(
            `标识存在跨列冲突，无法在文本名单中单独取消「${targetUser.username}」而不影响「${user.username}」。`,
          );
          return false;
        }
        appended.push(safe);
        for (const matchedId of matchUsersForToken(safe, knownUsers)) coveredIds.add(matchedId);
      }
      if (appended.length) {
        nextInput = nextInput ? `${nextInput}\n${appended.join('\n')}` : appended.join('\n');
      }
    } else {
      const currentTokens = parseRosterIdentifiers(nextInput);
      const coveredIds = new Set<number>();
      for (const token of currentTokens) {
        for (const id of resolveTokenIdsFallback(token, knownUsers)) coveredIds.add(id);
      }
      if (!coveredIds.has(targetUser.user_id)) {
        const safe = pickLocalSafeIdentifier(targetUser, desiredSelected, knownUsers);
        if (!safe) {
          rosterSyncTick.value += 1;
          notify.warn(
            `标识「${targetUser.username}」与其他未勾选用户的学号冲突，无法在文本名单中单独勾选。`,
          );
          return false;
        }
        nextInput = nextInput ? `${nextInput}\n${safe}` : safe;
      }
    }

    invalidateRosterResolve();
    participantIds.value = [...desiredSelected];
    participantInput.value = nextInput;
    rosterRequiresResolve.value = true;
    return true;
  }

  async function processCleanToggle(
    targetUser: ContestRosterUser,
    selected: boolean,
    myCheckboxEpoch: number,
  ): Promise<'committed' | 'blocked' | 'aborted'> {
    if (!rosterEditable.value || myCheckboxEpoch !== checkboxEpoch) return 'aborted';
    if (rosterDirty.value) {
      return applyDirtyToggle(targetUser, selected) ? 'committed' : 'blocked';
    }
    const currentSelected = new Set(participantIds.value);
    if (selected === currentSelected.has(targetUser.user_id)) return 'committed';

    const desiredSelected = new Set(currentSelected);
    if (selected) desiredSelected.add(targetUser.user_id);
    else desiredSelected.delete(targetUser.user_id);

    const knownUsers = getKnownRosterUsers();
    const userById = new Map(knownUsers.map((user) => [user.user_id, user]));
    const capturedInput = participantInput.value;
    const capturedTokens = parseRosterIdentifiers(capturedInput);
    const capturedInputSig = JSON.stringify(capturedTokens);
    const capturedSelectedKey = JSON.stringify([...participantIds.value].sort((a, b) => a - b));
    const initialTokensToVerify = [
      ...capturedTokens,
      ...(selected ? candidateIdentifiersForUser(targetUser) : []),
    ];
    const needsNetwork = initialTokensToVerify.some(
      (token) => isValidContestText(token, 64) && !verifiedTokenMap.has(token),
    );
    if (needsNetwork) {
      checkboxVerifying.value = true;
      resolvingError.value = '';
    }

    try {
      const passAOk = await verifyTokensWithServer(
        initialTokensToVerify,
        myCheckboxEpoch,
        capturedInputSig,
        capturedSelectedKey,
      );
      if (!passAOk) {
        if (myCheckboxEpoch === checkboxEpoch) {
          pendingToggleQueue.length = 0;
          checkboxVerifying.value = false;
          rosterSyncTick.value += 1;
        }
        return 'aborted';
      }

      let nextInput = capturedInput;
      const collateralIds = new Set<number>();
      if (!selected) {
        nextInput = removeMatchingTokensFromText(nextInput, (token) => {
          const ids = verifiedTokenMap.get(token) ?? [];
          const hasTarget = ids.includes(targetUser.user_id);
          const hasUnwanted = ids.some((id) => !desiredSelected.has(id));
          if (!hasTarget && !hasUnwanted) return false;
          for (const id of ids) {
            if (desiredSelected.has(id)) collateralIds.add(id);
          }
          return true;
        });
      } else {
        nextInput = removeMatchingTokensFromText(nextInput, (token) => {
          const ids = verifiedTokenMap.get(token) ?? [];
          const hasUnwanted = ids.some((id) => !desiredSelected.has(id));
          if (!hasUnwanted) return false;
          for (const id of ids) {
            if (desiredSelected.has(id)) collateralIds.add(id);
          }
          return true;
        });
        collateralIds.add(targetUser.user_id);
      }

      const remainingTokens = parseRosterIdentifiers(nextInput);
      const coveredIds = new Set<number>();
      for (const token of remainingTokens) {
        for (const id of verifiedTokenMap.get(token) ?? []) coveredIds.add(id);
      }

      const uncoveredIds = [...collateralIds].filter((id) => !coveredIds.has(id));
      if (uncoveredIds.length) {
        const candidateTokens: string[] = [];
        for (const id of uncoveredIds) {
          const user = userById.get(id);
          if (user) candidateTokens.push(...candidateIdentifiersForUser(user));
        }
        const needPassB = candidateTokens.some(
          (token) => isValidContestText(token, 64) && !verifiedTokenMap.has(token),
        );
        if (needPassB && !checkboxVerifying.value) {
          checkboxVerifying.value = true;
          resolvingError.value = '';
        }
        const passBOk = await verifyTokensWithServer(
          candidateTokens,
          myCheckboxEpoch,
          capturedInputSig,
          capturedSelectedKey,
        );
        if (!passBOk) {
          if (myCheckboxEpoch === checkboxEpoch) {
            pendingToggleQueue.length = 0;
            checkboxVerifying.value = false;
            rosterSyncTick.value += 1;
          }
          return 'aborted';
        }
      }

      const appended: string[] = [];
      for (const id of uncoveredIds) {
        if (coveredIds.has(id)) continue;
        const user = userById.get(id);
        if (!user) continue;
        const safe = pickVerifiedSafeIdentifier(user, desiredSelected, verifiedTokenMap);
        if (!safe) {
          if (myCheckboxEpoch === checkboxEpoch) {
            rosterSyncTick.value += 1;
            notify.warn(
              selected
                ? `标识「${targetUser.username}」与其他未勾选用户的标识存在跨列冲突，无法在文本名单中单独勾选。`
                : `标识存在跨列冲突，无法在文本名单中无损同步取消「${targetUser.username}」而不影响「${user.username}」。`,
            );
          }
          return 'blocked';
        }
        appended.push(safe);
        for (const matchedId of verifiedTokenMap.get(safe) ?? []) coveredIds.add(matchedId);
      }
      if (appended.length) {
        nextInput = nextInput ? `${nextInput}\n${appended.join('\n')}` : appended.join('\n');
      }

      const nextTokens = parseRosterIdentifiers(nextInput);
      const predictedIds = new Set<number>();
      for (const token of nextTokens) {
        for (const id of verifiedTokenMap.get(token) ?? []) predictedIds.add(id);
      }
      const sameSet =
        predictedIds.size === desiredSelected.size &&
        [...desiredSelected].every((id) => predictedIds.has(id));
      if (!sameSet) {
        if (myCheckboxEpoch === checkboxEpoch) {
          rosterSyncTick.value += 1;
          notify.warn(
            `标识存在跨列冲突，无法在文本名单中无损同步「${targetUser.username}」的勾选状态。`,
          );
        }
        return 'blocked';
      }

      const liveSelectedKey = JSON.stringify([...participantIds.value].sort((a, b) => a - b));
      if (
        myCheckboxEpoch !== checkboxEpoch ||
        rosterInputSignature(participantInput.value) !== capturedInputSig ||
        liveSelectedKey !== capturedSelectedKey
      ) {
        if (myCheckboxEpoch === checkboxEpoch) {
          pendingToggleQueue.length = 0;
          checkboxVerifying.value = false;
          rosterSyncTick.value += 1;
        }
        return 'aborted';
      }

      participantIds.value = [...desiredSelected];
      participantInput.value = nextInput;
      resolvedInputSignature.value = JSON.stringify(nextTokens);
      rosterRequiresResolve.value = false;
      return 'committed';
    } catch (reason) {
      if (myCheckboxEpoch !== checkboxEpoch) return 'aborted';
      pendingToggleQueue.length = 0;
      checkboxVerifying.value = false;
      rosterSyncTick.value += 1;
      if (!isAuthHandled(reason)) {
        resolvingError.value = errorMessage(reason);
        if (resolvingError.value) notify.error(resolvingError.value);
      }
      return 'aborted';
    }
  }

  async function drainCheckboxQueue(myCheckboxEpoch: number) {
    drainingToggles = true;
    try {
      while (myCheckboxEpoch === checkboxEpoch && pendingToggleQueue.length > 0) {
        const next = pendingToggleQueue.shift()!;
        const outcome = await processCleanToggle(next.user, next.selected, myCheckboxEpoch);
        if (myCheckboxEpoch !== checkboxEpoch || outcome === 'aborted') break;
      }
    } finally {
      if (myCheckboxEpoch === checkboxEpoch) {
        drainingToggles = false;
        checkboxVerifying.value = false;
      }
    }
  }

  function setParticipantSelected(targetUser: ContestRosterUser, selected: boolean) {
    if (!rosterEditable.value || action.busy.value) return false;
    // Dirty path runs synchronously and cancels any in-flight clean verification.
    if (rosterDirty.value) {
      return applyDirtyToggle(targetUser, selected);
    }
    // Cancel any in-flight roster resolve (without cancelling queued checkbox toggles).
    if (rosterResolving.value) cancelInFlightResolve();
    pendingToggleQueue.push({ user: targetUser, selected });
    if (!drainingToggles) {
      const myCheckboxEpoch = ++checkboxEpoch;
      void drainCheckboxQueue(myCheckboxEpoch);
    }
    return true;
  }

  async function load() {
    invalidateRosterResolve();
    loading.value = true;
    error.value = '';
    saveOutcome.value = null;
    reconcilePendingIds.clear();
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
        openCaseResult.value = current.open_case_result;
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
    if (!rosterEditable.value || action.busy.value) return false;
    cancelPendingCheckboxToggles();
    const requestEpoch = ++resolveEpoch;
    const capturedTokens = parseRosterIdentifiers(participantInput.value);
    const capturedSignature = JSON.stringify(capturedTokens);
    const uniqueTokens = [...new Set(capturedTokens)];
    resolvingError.value = '';

    if (uniqueTokens.length === 0) {
      rosterResolving.value = false;
      inFlightSignature.value = null;
      participantOptions.value = [...participants.value];
      participantIds.value = [];
      unmatched.value = [];
      verifiedTokenMap.clear();
      resolvedInputSignature.value = capturedSignature;
      rosterRequiresResolve.value = false;
      return true;
    }

    rosterResolving.value = true;
    inFlightSignature.value = capturedSignature;
    try {
      const queryable: string[] = [];
      const missed: string[] = [];
      for (const token of uniqueTokens) {
        if (isValidContestText(token, 64)) queryable.push(token);
        else missed.push(token);
      }

      const matchedMap = new Map<number, ContestRosterUser>();
      const verifiedBatch = new Map<string, number[]>();
      for (const token of uniqueTokens) {
        if (!isValidContestText(token, 64)) verifiedBatch.set(token, []);
      }
      for (let offset = 0; offset < queryable.length; offset += RESOLVE_CHUNK_SIZE) {
        const chunk = queryable.slice(offset, offset + RESOLVE_CHUNK_SIZE);
        const result = await resolveContestUsers(
          {
            usernames: chunk,
            student_nos: chunk.filter((token) => isValidContestText(token, 32)),
          },
          client,
        );
        if (requestEpoch !== resolveEpoch) return false;
        if (rosterInputSignature(participantInput.value) !== capturedSignature) {
          rosterResolving.value = false;
          inFlightSignature.value = null;
          notify.warn('名单输入在解析期间已修改，请重新点击「解析名单」确认。');
          return false;
        }
        for (const user of result.matched) matchedMap.set(user.user_id, user);
        const unmatchedUsernames = new Set(result.unmatched_usernames);
        const unmatchedStudentNos = new Set(result.unmatched_student_nos);
        for (const token of chunk) {
          verifiedBatch.set(token, matchUsersForToken(token, result.matched));
          const missedUsername = unmatchedUsernames.has(token);
          const missedStudentNo = !isValidContestText(token, 32) || unmatchedStudentNos.has(token);
          if (missedUsername && missedStudentNo) missed.push(token);
        }
      }

      if (requestEpoch !== resolveEpoch) return false;
      if (rosterInputSignature(participantInput.value) !== capturedSignature) {
        rosterResolving.value = false;
        inFlightSignature.value = null;
        notify.warn('名单输入在解析期间已修改，请重新点击「解析名单」确认。');
        return false;
      }

      const uniqueMatches = [...matchedMap.values()];
      const nextOptions = new Map<number, ContestRosterUser>();
      for (const user of uniqueMatches) nextOptions.set(user.user_id, user);
      for (const user of participants.value) {
        if (!nextOptions.has(user.user_id)) nextOptions.set(user.user_id, user);
      }
      participantOptions.value = [...nextOptions.values()];
      participantIds.value = uniqueMatches.map((user) => user.user_id);
      const uniqueMissed = [...new Set(missed)];
      unmatched.value = uniqueMissed;
      for (const [token, ids] of verifiedBatch) verifiedTokenMap.set(token, ids);
      resolvedInputSignature.value = capturedSignature;
      rosterRequiresResolve.value = false;
      rosterResolving.value = false;
      inFlightSignature.value = null;
      if (uniqueMissed.length) notify.warn(`未匹配到参赛用户：${uniqueMissed.join('、')}。`);
      return true;
    } catch (reason) {
      if (requestEpoch !== resolveEpoch) return false;
      rosterResolving.value = false;
      inFlightSignature.value = null;
      if (!isAuthHandled(reason)) {
        resolvingError.value = errorMessage(reason);
        if (resolvingError.value) notify.error(resolvingError.value);
      }
      return false;
    }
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
    if (rosterDirty.value) {
      saveField.value = 'roster';
      action.error.value = '学生名单有未解析的改动，请先点击「解析名单」确认增减后再保存。';
      notify.warn(action.error.value);
      return false;
    }
    const targetContestId = contestId;
    const selectedSnapshot = new Set(participantIds.value);
    if (
      targetContestId === undefined &&
      accessMode.value !== 'public' &&
      selectedSnapshot.size > PARTICIPANT_WRITE_CHUNK_SIZE
    ) {
      saveField.value = 'roster';
      action.error.value =
        '创建比赛单次最多直接导入 1000 名参赛者，超出部分请在创建后进入编辑页继续添加。';
      notify.error(action.error.value);
      return false;
    }
    saved.value = '';
    saveOutcome.value = null;
    const start = startTime.value;
    const end = endTime.value;
    let failedField: SaveField | undefined;
    const original = new Set(participants.value.map((user) => user.user_id));
    const rawAdditions = [...selectedSnapshot].filter((id) => !original.has(id));
    const rawRemovals = [...original].filter((id) => !selectedSnapshot.has(id));
    const hadReconcilePending = reconcilePendingIds.size > 0;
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
          open_case_result: openCaseResult.value,
          password: passwordInputVisible.value && password.value ? password.value : undefined,
          problems: lineup.problems.value.map((problem) => ({ ...problem })),
          start_time: start.toISOString(),
          title: title.value.trim(),
        };
        if (targetContestId === undefined) {
          const request: ContestCreate = {
            ...body,
            collaborator_ids: collaboratorIds.value,
            participant_ids: accessMode.value === 'public' ? [] : [...selectedSnapshot],
          };
          createdId.value = (await createAdminContest(request, client)).id;
          notify.success(`比赛已创建，编号 ${createdId.value}。`);
          return;
        }

        const withoutPassword = JSON.stringify({ ...body, password: undefined });
        if (body.password || withoutPassword !== savedCore) {
          const latest = await getAdminContest(targetContestId, client);
          if (!latest.can_edit_core) throw new ApiError(403, 'PERM_RESOURCE_OWNERSHIP_REQUIRED');
          const openCaseResultChanged =
            openCaseResult.value !== (detail.value?.open_case_result ?? false);
          const sentCore: ContestWrite = {
            ...body,
            code_share: latest.code_share,
            open_case_result: openCaseResultChanged
              ? body.open_case_result
              : latest.open_case_result,
          };
          await updateAdminContest(targetContestId, sentCore, client);
          openCaseResult.value = sentCore.open_case_result;
          savedCore = JSON.stringify({ ...sentCore, password: undefined });
          if (detail.value) {
            detail.value = {
              ...detail.value,
              access_mode: sentCore.access_mode,
              code_share: sentCore.code_share,
              hide_admin_in_rank: sentCore.hide_admin_in_rank,
              is_visible: sentCore.is_visible,
              open_case_result: sentCore.open_case_result,
              has_password:
                sentCore.access_mode === 'protected'
                  ? Boolean(sentCore.password || latest.has_password)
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
          await replaceContestCollaborators(targetContestId, nextCollaborators, client);
          if (detail.value)
            detail.value.collaborators = collaboratorOptions.value.filter((user) =>
              nextCollaborators.includes(user.user_id),
            );
          confirmed.push('协助用户已保存');
        }
      }
      if (
        targetContestId === undefined ||
        !canManage.value ||
        !rosterLoaded.value ||
        (!hadReconcilePending && !rawAdditions.length && !rawRemovals.length)
      )
        return;

      failedField = 'roster';
      let latestList: ContestRosterUser[];
      try {
        latestList = await listContestParticipants(targetContestId, client);
      } catch (reason) {
        const uncertain = !isProvablyRejected(reason);
        saveOutcome.value = {
          severity: uncertain ? 'warn' : 'error',
          confirmed: [...confirmed],
          issueKind: uncertain ? 'uncertain' : 'rejected',
          issue: uncertain
            ? '核对服务端当前参赛名单时请求未确认（结果待核对），未发送新的增减请求，请稍后重试保存。'
            : `读取服务端当前参赛名单失败：${errorMessage(reason) || '服务端拒绝该请求'}（未发送新的增减请求）。`,
          skipped: [],
        };
        throw reason;
      }

      const latestMap = new Map(latestList.map((user) => [user.user_id, user]));
      const latestIds = new Set(latestMap.keys());
      if (reconcilePendingIds.size > 0) {
        const nextBaseline = new Map(participants.value.map((user) => [user.user_id, user]));
        for (const id of reconcilePendingIds) {
          const serverUser = latestMap.get(id);
          if (serverUser) nextBaseline.set(id, serverUser);
          else nextBaseline.delete(id);
        }
        participants.value = [...nextBaseline.values()];
        reconcilePendingIds.clear();
      }

      const reconciledBaselineIds = new Set(participants.value.map((user) => user.user_id));
      const pendingAdditions = [...selectedSnapshot].filter(
        (id) => !reconciledBaselineIds.has(id) && !latestIds.has(id),
      );
      const pendingRemovals = [...reconciledBaselineIds].filter(
        (id) => !selectedSnapshot.has(id) && latestIds.has(id),
      );

      // Sync already-satisfied target members into local baseline without adopting unrelated concurrent additions.
      {
        let changed = false;
        const nextBaseline = new Map(participants.value.map((user) => [user.user_id, user]));
        for (const id of selectedSnapshot) {
          if (!nextBaseline.has(id) && latestMap.has(id)) {
            nextBaseline.set(id, latestMap.get(id)!);
            changed = true;
          }
        }
        for (const id of reconciledBaselineIds) {
          if (!selectedSnapshot.has(id) && !latestIds.has(id)) {
            nextBaseline.delete(id);
            changed = true;
          }
        }
        if (changed) participants.value = [...nextBaseline.values()];
      }

      const optionById = new Map(getKnownRosterUsers().map((user) => [user.user_id, user]));
      let confirmedAddCoverage = 0;
      let confirmedRemoveCoverage = 0;
      const appendConfirmedCoverage = () => {
        if (confirmedAddCoverage > 0) {
          confirmed.push(`已确认添加请求覆盖 ${confirmedAddCoverage} 人`);
        }
        if (confirmedRemoveCoverage > 0) {
          confirmed.push(`已确认移除请求覆盖 ${confirmedRemoveCoverage} 人`);
        }
      };

      for (
        let offset = 0;
        offset < pendingAdditions.length;
        offset += PARTICIPANT_WRITE_CHUNK_SIZE
      ) {
        const chunk = pendingAdditions.slice(offset, offset + PARTICIPANT_WRITE_CHUNK_SIZE);
        try {
          await addContestParticipants(targetContestId, chunk, client);
          confirmedAddCoverage += chunk.length;
          const nextBaseline = new Map(participants.value.map((user) => [user.user_id, user]));
          for (const id of chunk) {
            const user = optionById.get(id);
            if (user) nextBaseline.set(id, user);
          }
          participants.value = [...nextBaseline.values()];
        } catch (reason) {
          for (const id of chunk) reconcilePendingIds.add(id);
          appendConfirmedCoverage();
          const skippedAdds = pendingAdditions.length - offset - chunk.length;
          const skipped: string[] = [];
          if (skippedAdds > 0) skipped.push(`未执行添加请求覆盖 ${skippedAdds} 人`);
          if (pendingRemovals.length > 0) {
            skipped.push(`未执行移除请求覆盖 ${pendingRemovals.length} 人`);
          }
          const uncertain = !isProvablyRejected(reason);
          saveOutcome.value = {
            severity: uncertain ? 'warn' : 'error',
            confirmed: [...confirmed],
            issueKind: uncertain ? 'uncertain' : 'rejected',
            issue: uncertain
              ? `添加请求（覆盖 ${chunk.length} 人）结果待核对，已停止后续分片且未自动重发；再次点击「保存」将先核对服务端现状。`
              : `添加请求（覆盖 ${chunk.length} 人）失败：${errorMessage(reason) || '服务端拒绝该请求'}（已停止后续分片）。`,
            skipped,
          };
          throw reason;
        }
      }

      for (
        let offset = 0;
        offset < pendingRemovals.length;
        offset += PARTICIPANT_WRITE_CHUNK_SIZE
      ) {
        const chunk = pendingRemovals.slice(offset, offset + PARTICIPANT_WRITE_CHUNK_SIZE);
        try {
          await removeContestParticipants(targetContestId, chunk, client);
          confirmedRemoveCoverage += chunk.length;
          const chunkSet = new Set(chunk);
          participants.value = participants.value.filter((user) => !chunkSet.has(user.user_id));
        } catch (reason) {
          for (const id of chunk) reconcilePendingIds.add(id);
          appendConfirmedCoverage();
          const skippedRems = pendingRemovals.length - offset - chunk.length;
          const skipped: string[] = [];
          if (skippedRems > 0) skipped.push(`未执行移除请求覆盖 ${skippedRems} 人`);
          const uncertain = !isProvablyRejected(reason);
          saveOutcome.value = {
            severity: uncertain ? 'warn' : 'error',
            confirmed: [...confirmed],
            issueKind: uncertain ? 'uncertain' : 'rejected',
            issue: uncertain
              ? `批量移除请求（覆盖 ${chunk.length} 人）结果待核对，已停止后续分片且未自动重发；再次点击「保存」将先核对服务端现状。`
              : `批量移除请求（覆盖 ${chunk.length} 人）失败：${errorMessage(reason) || '服务端拒绝该请求'}（已停止后续分片）。`,
            skipped,
          };
          throw reason;
        }
      }

      appendConfirmedCoverage();
    });
    if (!completed) {
      saveField.value = failedField;
      if (!saveOutcome.value && confirmed.length > 0) {
        saveOutcome.value = {
          severity: 'error',
          confirmed: [...confirmed],
          issueKind: 'rejected',
          issue: action.error.value || '保存未完成，请检查后重试。',
          skipped: [],
        };
      }
    }
    if (confirmed.length) {
      saved.value = confirmed.join('。') + '。';
      if (completed) notify.success(saved.value);
    } else if (completed && hadReconcilePending) {
      saved.value = '已核对服务端名单，当前无剩余变更。';
      notify.success(saved.value);
    }
    if (targetContestId !== undefined && completed) await load();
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
    openCaseResult,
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
    selectedIdSet,
    baselineIdSet,
    pendingAdditions,
    pendingRemovals,
    participantDiffStatus,
    participantFilter,
    filteredParticipants,
    rosterLoaded,
    rosterEditable,
    rosterDirty,
    rosterSyncTick,
    setParticipantSelected,
    resetParticipants,
    saved,
    saveOutcome,
    participantInput,
    unmatched,
    languages,
    action,
    canEditCore,
    canManage,
    resolveParticipants,
    resolving,
    resolvingSameInput,
    upload,
    uploadImages,
    load,
    save,
  };
}
