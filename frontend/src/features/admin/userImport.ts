import { useApiClient } from '@/api/client';
import { ApiError, isAuthHandled, unwrap } from '@/api/errors';
import type { AuthUser } from '@/features/auth/session';
import { useNotify } from '@/shared/notify';
import { computed, onScopeDispose, ref, watch } from 'vue';
import { hasAdminPermission } from './access';
import { checkImportUsers, importUsersWithStatus, type UserImport } from './api';
import {
  downloadExcel,
  excelAccountText,
  randomResultLifetime,
  useBulkUserResult,
} from './bulkUserResult';
import { randomInitialPassword, type BulkMode } from './bulkUserSettings';
import { useAdminAction, useAdminActor, useAdminError } from './requests';

export const spreadsheetLimit = 5 * 1024 * 1024;
export const maxBatchUsers = 2000;
export const importChunkSize = 100;
export const maxManualPasswordChars = 128;

export type DraftUser = Omit<UserImport['items'][number], 'password'>;
export type PreviewUser = DraftUser & { id: number };
export type ConflictField = 'username' | 'email' | 'student_no';
export type RowRunStatus = 'pending' | 'created' | 'failed' | 'unknown' | 'unsubmitted';

export interface BulkPolicyOptions {
  mode: BulkMode;
  expiry: Date | null;
  expiryText: string;
  firstChange: boolean;
}

export interface ChunkRunState {
  active: boolean;
  phase: 'idle' | 'preflight' | 'importing' | 'completed' | 'halted';
  totalRows: number;
  totalChunks: number;
  completedChunks: number;
  currentChunk: number;
  createdCount: number;
  failedCount: number;
  unknownCount: number;
  unsubmittedCount: number;
  haltReason: string;
  rowStatuses: Record<number, RowRunStatus>;
}

interface FrozenRowMeta {
  id: number;
  username: string;
  nickname?: string;
  email?: string;
  student_no?: string;
}

function emptyRunState(): ChunkRunState {
  return {
    active: false,
    phase: 'idle',
    totalRows: 0,
    totalChunks: 0,
    completedChunks: 0,
    currentChunk: 0,
    createdCount: 0,
    failedCount: 0,
    unknownCount: 0,
    unsubmittedCount: 0,
    haltReason: '',
    rowStatuses: {},
  };
}

/**
 * Matches backend `normalize_and_validate_username` (ASCII-only lowercase, no Unicode case folding).
 */
export function normalizeUsername(raw: string): string {
  return raw.trim().replace(/[A-Z]/g, (ch) => String.fromCharCode(ch.charCodeAt(0) + 32));
}

export function isValidUsername(raw: string): boolean {
  return /^[A-Za-z0-9_]{4,20}$/.test(raw.trim());
}

export function normalizeEmail(raw?: string | null): string | undefined {
  const trimmed = raw?.trim();
  return trimmed ? trimmed.toLowerCase() : undefined;
}

function hasControlOrWhitespace(value: string): boolean {
  if (/\s/.test(value)) return true;
  for (let index = 0; index < value.length; index += 1) {
    const code = value.charCodeAt(index);
    if (code <= 0x1f || code === 0x7f) return true;
  }
  return false;
}

export function isValidEmail(normalized: string): boolean {
  const chars = Array.from(normalized).length;
  if (chars < 3 || chars > 128) return false;
  if (hasControlOrWhitespace(normalized)) return false;
  const parts = normalized.split('@');
  if (parts.length !== 2) return false;
  const [local = '', domain = ''] = parts;
  return (
    local.length > 0 && domain.includes('.') && !domain.startsWith('.') && !domain.endsWith('.')
  );
}

export function normalizeStudentNo(raw?: string | null): string | undefined {
  const trimmed = raw?.trim();
  return trimmed ? trimmed : undefined;
}

export function isValidStudentNo(normalized: string): boolean {
  return normalized.length > 0 && normalized.length <= 32 && /^[A-Za-z0-9_-]+$/.test(normalized);
}

export function conflictFieldLabel(field: ConflictField): string {
  switch (field) {
    case 'username':
      return '用户名';
    case 'email':
      return '邮箱';
    case 'student_no':
      return '学号';
  }
}

export function findInternalDuplicates(rows: readonly PreviewUser[]): Map<number, ConflictField[]> {
  const byUsername = new Map<string, number[]>();
  const byEmail = new Map<string, number[]>();
  const byStudentNo = new Map<string, number[]>();

  const push = (map: Map<string, number[]>, key: string | undefined, id: number) => {
    if (!key) return;
    const list = map.get(key);
    if (list) list.push(id);
    else map.set(key, [id]);
  };

  for (const row of rows) {
    const username = normalizeUsername(row.username);
    if (username) push(byUsername, username, row.id);
    push(byEmail, normalizeEmail(row.email), row.id);
    push(byStudentNo, normalizeStudentNo(row.student_no), row.id);
  }

  const duplicates = new Map<number, ConflictField[]>();
  const mark = (map: Map<string, number[]>, field: ConflictField) => {
    for (const ids of map.values()) {
      if (ids.length < 2) continue;
      for (const id of ids) {
        const fields = duplicates.get(id);
        if (fields) {
          if (!fields.includes(field)) fields.push(field);
        } else {
          duplicates.set(id, [field]);
        }
      }
    }
  };

  mark(byUsername, 'username');
  mark(byEmail, 'email');
  mark(byStudentNo, 'student_no');
  return duplicates;
}

export async function parseUserWorkbook(file: File): Promise<DraftUser[]> {
  if (!/\.xlsx?$/i.test(file.name) || file.size > spreadsheetLimit) {
    throw new Error('请选择不超过 5 MB 的 XLS 或 XLSX 文件。');
  }
  const bytes = new Uint8Array(await file.arrayBuffer());
  const signature = bytes.slice(0, 4).join(',');
  if (signature !== '80,75,3,4' && signature !== '208,207,17,224') {
    throw new Error('文件内容不是旧模板使用的 Excel 工作簿。');
  }
  const { read, utils } = await import('xlsx');
  const workbook = read(bytes, {
    type: 'array',
    sheets: 0,
    sheetRows: maxBatchUsers + 6,
    cellFormula: false,
    cellHTML: false,
  });
  const sheet = workbook.Sheets[workbook.SheetNames[0] ?? ''];
  const used = sheet?.['!fullref'] ?? sheet?.['!ref'];
  if (!sheet || !used) throw new Error('工作簿没有可用的第一张表。');
  const tail = utils.decode_range(used).e.r;
  if (tail > maxBatchUsers + 4) throw new Error(`单个工作表最多导入 ${maxBatchUsers} 行。`);
  if (tail < 5) throw new Error('旧模板从第一张表第 6 行开始读取。');
  const rows = utils.sheet_to_json<string[]>(sheet, {
    header: 1,
    raw: false,
    defval: '',
    range: { s: { r: 5, c: 1 }, e: { r: tail, c: 3 } },
    blankrows: true,
  });
  return rows.flatMap(([username = '', name = '', group = ''], index) => {
    if (!username.trim() && !name.trim() && !group.trim()) return [];
    if (!username.trim() || !name.trim()) {
      throw new Error(`第 ${index + 6} 行需要学号和姓名。`);
    }
    return [
      {
        username: username.trim(),
        student_no: username.trim(),
        nickname: group.trim() + name.trim(),
      },
    ];
  });
}

function hasControlCharacter(value: string): boolean {
  for (let index = 0; index < value.length; index += 1) {
    const code = value.charCodeAt(index);
    if (code <= 0x1f || (code >= 0x7f && code <= 0x9f)) return true;
  }
  return false;
}

/**
 * Matches backend `validate_manual_password`: trimmed non-empty, <= 128 Unicode scalar values,
 * no C0/DEL/C1 control characters, and excluding case-insensitive trimmed reserved value `reset`.
 * Never echoes the submitted password in returned messages.
 */
export function validateManualPassword(password: string): string | null {
  if (!password.trim()) return '缺少密码';
  if (hasControlCharacter(password)) return '密码不能包含控制字符';
  if (Array.from(password).length > maxManualPasswordChars) {
    return `密码长度不能超过 ${maxManualPasswordChars} 个字符`;
  }
  if (password.trim().toLowerCase() === 'reset') return '密码不能使用保留值 reset';
  return null;
}

function splitGeneratorColumn(value: string) {
  return value.replaceAll('\r\n', '\n').replace(/\n$/, '').split('\n');
}

export function parseGeneratorLines(
  names: string,
  nicknames: string,
  passwords?: string,
  rememberPassword?: (rowId: number, password: string) => void,
): PreviewUser[] {
  const usernames = splitGeneratorColumn(names);
  const nick = splitGeneratorColumn(nicknames);
  const manual = passwords === undefined ? [] : splitGeneratorColumn(passwords);
  const length = Math.max(usernames.length, nick.length, manual.length);
  const rows: PreviewUser[] = [];
  for (let index = 0; index < length; index += 1) {
    const id = index + 1;
    const username = usernames[index]?.trim();
    const nickname = nick[index]?.trim() || undefined;
    const password = manual[index] ?? '';
    if (!username) {
      if (nickname || password.trim()) throw new Error(`第 ${id} 行缺少用户名。`);
      continue;
    }
    if (passwords !== undefined) {
      const passwordError = validateManualPassword(password);
      if (passwordError) throw new Error(`第 ${id} 行${passwordError}。`);
    }
    if (rows.length === maxBatchUsers)
      throw new Error(`第 ${id} 行超过每批 ${maxBatchUsers} 个账号的上限。`);
    rows.push({ id, username, nickname });
    if (passwords !== undefined) rememberPassword?.(id, password);
  }
  if (!rows.length) throw new Error('第 1 行缺少用户名，每批至少需要一个账号。');
  return rows;
}

export function useUserImport() {
  const client = useApiClient();
  const selectedFiles = ref<File[]>([]);
  const uploadedFiles = ref<File[]>([]);
  const users = ref<PreviewUser[]>([]);
  const parsing = ref(false);
  const validation = ref('');
  const inputError = ref('');
  const expiryInvalid = ref(false);
  const visible = ref(false);
  const preview = ref<BulkPolicyOptions>();
  const rowPasswords = new Map<number, string>();
  const manualPasswords = new Map<number, string>();
  const passwordVersion = ref(0);
  const manualReady = ref(false);
  const unavailable = ref(false);
  const unknownOutcome = ref(false);
  const draftRevision = ref(0);
  const lastExportedRevision = ref<number | null>(null);
  const exportingDraft = ref(false);
  const checkingConflicts = ref(false);
  const dbConflicts = ref<Map<number, ConflictField[]>>(new Map());
  const preflightChecked = ref(false);
  const previewPasswordsExpired = ref(false);
  const runState = ref<ChunkRunState>(emptyRunState());

  const notify = useNotify();
  const formatAdminError = useAdminError();
  const { busy, error, run } = useAdminAction({ notifyError: false });
  const { user, permits } = useAdminActor();

  function describeImportError(reason: unknown, fallback: string): string {
    if (isAuthHandled(reason)) return '';
    if (reason instanceof ApiError) {
      if (reason.status === 401) return formatAdminError(reason);
      if (reason.status >= 400 && reason.status < 500) {
        if (reason.serverMessage) return reason.serverMessage;
        if (reason.code === 'INITIAL_PASSWORD_MODE_UNAVAILABLE') {
          return '固定初始密码模式不可用，请选择其他方式。';
        }
        return formatAdminError(reason) || `HTTP ${reason.status}`;
      }
      return reason.message || fallback;
    }
    return fallback;
  }

  let revision = 0;
  let activeRunRevision = 0;
  let nextRowId = 1;
  let draftSource: 'paste' | 'file' | null = null;
  let disposed = false;
  let activeCustomSecretBox: { value: string } | null = null;
  let haltedPreviewTimer: ReturnType<typeof setTimeout> | undefined;

  function clearHaltedPreviewTimer() {
    if (haltedPreviewTimer !== undefined) {
      clearTimeout(haltedPreviewTimer);
      haltedPreviewTimer = undefined;
    }
  }

  function wipeHaltedPreviewPasswords() {
    clearHaltedPreviewTimer();
    if (rowPasswords.size > 0) {
      rowPasswords.clear();
      passwordVersion.value += 1;
    }
    if (runState.value.phase === 'halted' && preview.value?.mode === 'RANDOM_ALPHANUMERIC_10') {
      previewPasswordsExpired.value = true;
    }
  }

  function startHaltedPreviewTimer() {
    clearHaltedPreviewTimer();
    if (preview.value?.mode === 'RANDOM_ALPHANUMERIC_10' && rowPasswords.size > 0) {
      haltedPreviewTimer = setTimeout(wipeHaltedPreviewPasswords, randomResultLifetime);
    }
  }

  const result = useBulkUserResult(() => user.value, client, {
    onSensitiveCleared: () => {
      if (runState.value.phase === 'halted') {
        wipeHaltedPreviewPasswords();
      }
    },
    onAuthInvalidated: () => {
      clear();
    },
  });

  function wipeTransientSecrets() {
    clearHaltedPreviewTimer();
    rowPasswords.clear();
    manualPasswords.clear();
    manualReady.value = false;
    previewPasswordsExpired.value = false;
    if (activeCustomSecretBox) {
      activeCustomSecretBox.value = '';
      activeCustomSecretBox = null;
    }
    passwordVersion.value += 1;
  }

  function clear() {
    revision += 1;
    activeRunRevision += 1;
    wipeTransientSecrets();
    result.clear();
    users.value = [];
    visible.value = false;
    preview.value = undefined;
    draftSource = null;
    unknownOutcome.value = false;
    validation.value = '';
    inputError.value = '';
    error.value = '';
    dbConflicts.value = new Map();
    preflightChecked.value = false;
    lastExportedRevision.value = null;
    runState.value = emptyRunState();
    draftRevision.value += 1;
  }

  function invalidateDraftForInputError(message: string) {
    revision += 1;
    activeRunRevision += 1;
    wipeTransientSecrets();
    result.invalidateOnDraftChange();
    users.value = [];
    visible.value = false;
    draftSource = null;
    unknownOutcome.value = false;
    dbConflicts.value = new Map();
    preflightChecked.value = false;
    runState.value = emptyRunState();
    inputError.value = message;
    draftRevision.value += 1;
  }

  watch([user, () => permits('user:create')], clear, { flush: 'sync' });
  window.addEventListener('pagehide', clear);
  onScopeDispose(() => {
    disposed = true;
    window.removeEventListener('pagehide', clear);
    clear();
  });

  const internalDuplicates = computed(() => findInternalDuplicates(users.value));

  const rowFormatErrors = computed(() => {
    const map = new Map<number, string>();
    for (const row of users.value) {
      if (!isValidUsername(row.username)) {
        map.set(row.id, '用户名须为 4 至 20 位字母、数字或下划线');
        continue;
      }
      const email = normalizeEmail(row.email);
      if (email && !isValidEmail(email)) {
        map.set(row.id, '邮箱格式无效');
        continue;
      }
      const studentNo = normalizeStudentNo(row.student_no);
      if (studentNo && !isValidStudentNo(studentNo)) {
        map.set(row.id, '学号格式无效（限 32 位以内字母、数字、-、_）');
      }
    }
    return map;
  });

  const batchError = computed(() => {
    if (inputError.value) return inputError.value;
    if (!users.value.length || users.value.length > maxBatchUsers) {
      return `每批应包含 1–${maxBatchUsers} 名用户。`;
    }
    if (rowFormatErrors.value.size > 0) {
      const firstError = rowFormatErrors.value.values().next().value;
      return firstError ?? '存在格式无效的用户记录。';
    }
    if (internalDuplicates.value.size > 0) {
      const fields = new Set<ConflictField>();
      for (const rowFields of internalDuplicates.value.values()) {
        for (const field of rowFields) fields.add(field);
      }
      const labels = Array.from(fields, conflictFieldLabel).join('、');
      return `批内存在重复${labels}（共 ${internalDuplicates.value.size} 行），请先处理。`;
    }
    return '';
  });

  const draftActionError = computed(() => {
    if (batchError.value) return batchError.value;
    if (expiryInvalid.value) return '过期时间无效，请先修正。';
    if (dbConflicts.value.size > 0) {
      return `存在 ${dbConflicts.value.size} 行库内冲突，请先修改或移除后再操作。`;
    }
    return '';
  });

  const exportStale = computed(
    () => lastExportedRevision.value !== null && lastExportedRevision.value !== draftRevision.value,
  );

  const hasDraftPasswords = computed(() => {
    void passwordVersion.value;
    return (
      preview.value?.mode === 'RANDOM_ALPHANUMERIC_10' &&
      users.value.length > 0 &&
      users.value.every((row) => rowPasswords.has(row.id))
    );
  });

  const retryableRows = computed(() => {
    if (runState.value.phase !== 'halted') return [];
    const statuses = runState.value.rowStatuses;
    return users.value.filter(
      (row) => statuses[row.id] === 'failed' || statuses[row.id] === 'unsubmitted',
    );
  });

  const retryableRowIds = computed(() => retryableRows.value.map((row) => row.id));

  const retryRandomPasswordsReady = computed(() => {
    void passwordVersion.value;
    if (preview.value?.mode !== 'RANDOM_ALPHANUMERIC_10') return true;
    return (
      !previewPasswordsExpired.value &&
      retryableRows.value.length > 0 &&
      retryableRows.value.every((row) => rowPasswords.has(row.id))
    );
  });

  function getRowPassword(id: number): string {
    void passwordVersion.value;
    return rowPasswords.get(id) ?? '';
  }

  function assignRandomPasswords(rows: readonly PreviewUser[], preserveExisting: boolean): boolean {
    if (!globalThis.crypto?.getRandomValues) {
      error.value = '浏览器无法安全生成随机密码。';
      notify.error(error.value);
      return false;
    }
    const keptIds = new Set(rows.map((row) => row.id));
    if (!preserveExisting) {
      rowPasswords.clear();
    } else {
      for (const id of Array.from(rowPasswords.keys())) {
        if (!keptIds.has(id)) rowPasswords.delete(id);
      }
    }
    for (const row of rows) {
      if (!rowPasswords.has(row.id)) {
        rowPasswords.set(row.id, randomInitialPassword());
      }
    }
    previewPasswordsExpired.value = false;
    passwordVersion.value += 1;
    return true;
  }

  function resetConflictAndRunState() {
    clearHaltedPreviewTimer();
    previewPasswordsExpired.value = false;
    dbConflicts.value = new Map();
    preflightChecked.value = false;
    unknownOutcome.value = false;
    runState.value = emptyRunState();
  }

  function setDraftRows(
    rows: PreviewUser[],
    options: BulkPolicyOptions,
    opts?: { preservePasswords?: boolean; manualMap?: Map<number, string> },
  ): boolean {
    result.invalidateOnDraftChange();
    if (options.mode === 'RANDOM_ALPHANUMERIC_10') {
      if (!assignRandomPasswords(rows, opts?.preservePasswords ?? false)) return false;
      manualPasswords.clear();
      manualReady.value = false;
    } else if (options.mode === 'MANUAL_PER_ROW') {
      rowPasswords.clear();
      passwordVersion.value += 1;
      manualPasswords.clear();
      if (opts?.manualMap) {
        for (const [id, pwd] of opts.manualMap) manualPasswords.set(id, pwd);
        manualReady.value = rows.length > 0 && rows.every((row) => manualPasswords.has(row.id));
      } else {
        manualReady.value = false;
      }
    } else {
      rowPasswords.clear();
      manualPasswords.clear();
      manualReady.value = false;
      passwordVersion.value += 1;
    }

    users.value = rows;
    preview.value = { ...options };
    inputError.value = '';
    validation.value = '';
    error.value = '';
    visible.value = rows.length > 0;
    resetConflictAndRunState();
    draftRevision.value += 1;
    return true;
  }

  function updatePolicy(options: BulkPolicyOptions, isExpiryInvalid = false) {
    expiryInvalid.value = isExpiryInvalid;
    if (busy.value) return;
    if (!preview.value) {
      if (users.value.length > 0) preview.value = { ...options };
      return;
    }
    const prevExpiry = preview.value.expiry?.getTime() ?? null;
    const nextExpiry = options.expiry?.getTime() ?? null;
    const changed =
      prevExpiry !== nextExpiry ||
      preview.value.expiryText !== options.expiryText ||
      preview.value.firstChange !== options.firstChange;
    preview.value = { ...preview.value, ...options };
    if (changed && users.value.length > 0) {
      result.invalidateOnDraftChange();
      if (runState.value.phase === 'halted') {
        wipeHaltedPreviewPasswords();
      }
      draftRevision.value += 1;
    }
  }

  /**
   * Reconciles live paste edits by normalized username identity instead of 1-based line number.
   * Only unambiguous 1:1 matches reuse their prior stable row ID (and bound password);
   * inserted, renamed, or ambiguous duplicate rows always receive fresh IDs and passwords.
   */
  function reconcilePasteRows(
    parsedRows: PreviewUser[],
    preserveByIdentity: boolean,
    tempManual?: Map<number, string>,
  ): { rows: PreviewUser[]; manualMap?: Map<number, string> } {
    if (!preserveByIdentity) {
      const remappedManual = tempManual ? new Map<number, string>() : undefined;
      const rows = parsedRows.map((row) => {
        const stableId = nextRowId++;
        if (tempManual && remappedManual) {
          const pwd = tempManual.get(row.id);
          if (pwd !== undefined) remappedManual.set(stableId, pwd);
        }
        return { ...row, id: stableId };
      });
      return { rows, manualMap: remappedManual };
    }

    const prevByName = new Map<string, PreviewUser[]>();
    for (const row of users.value) {
      const key = normalizeUsername(row.username);
      const list = prevByName.get(key);
      if (list) list.push(row);
      else prevByName.set(key, [row]);
    }
    const nextCounts = new Map<string, number>();
    for (const row of parsedRows) {
      const key = normalizeUsername(row.username);
      nextCounts.set(key, (nextCounts.get(key) ?? 0) + 1);
    }

    const rows = parsedRows.map((row) => {
      const key = normalizeUsername(row.username);
      const prevMatches = prevByName.get(key);
      if (
        key &&
        prevMatches?.length === 1 &&
        nextCounts.get(key) === 1 &&
        prevMatches[0] &&
        rowPasswords.has(prevMatches[0].id)
      ) {
        return { ...row, id: prevMatches[0].id };
      }
      return { ...row, id: nextRowId++ };
    });

    return { rows };
  }

  function previewGenerator(
    columns: { names: string; nicknames: string; passwords: string },
    options: BulkPolicyOptions,
    opts?: { preserveExistingPasswords?: boolean; silentError?: boolean },
  ): boolean {
    if (!permits('user:create') || busy.value) return false;
    const manual = options.mode === 'MANUAL_PER_ROW';
    const tempManual = manual ? new Map<number, string>() : undefined;
    try {
      const parsed = parseGeneratorLines(
        columns.names,
        columns.nicknames,
        manual ? columns.passwords : undefined,
        tempManual ? (id, password) => tempManual.set(id, password) : undefined,
      );
      const preserve = Boolean(
        !manual && opts?.preserveExistingPasswords && draftSource === 'paste',
      );
      const { rows, manualMap } = reconcilePasteRows(parsed, preserve, tempManual);
      draftSource = 'paste';
      if (!preserve) {
        lastExportedRevision.value = null;
      }
      return setDraftRows(rows, options, {
        preservePasswords: preserve,
        manualMap,
      });
    } catch (reason) {
      tempManual?.clear();
      const message = reason instanceof Error ? reason.message : '无法生成账号预览。';
      invalidateDraftForInputError(message);
      if (!opts?.silentError) {
        notify.error(message);
      }
      return false;
    }
  }

  function editRowField(
    id: number,
    field: 'username' | 'nickname' | 'email' | 'student_no',
    rawValue: string,
  ) {
    if (busy.value) return;
    if (field === 'username' && preview.value?.mode === 'MANUAL_PER_ROW') return;
    const index = users.value.findIndex((row) => row.id === id);
    if (index === -1) return;
    const current = users.value[index];
    if (!current) return;
    const trimmed = rawValue.trim();
    const nextValue = field === 'username' ? trimmed : trimmed || undefined;
    if (current[field] === nextValue) return;

    const updated: PreviewUser = { ...current, [field]: nextValue };
    const copy = [...users.value];
    copy[index] = updated;
    users.value = copy;

    // Renaming a username in random mode issues a fresh password so a new identity never inherits the old one.
    if (
      field === 'username' &&
      preview.value?.mode === 'RANDOM_ALPHANUMERIC_10' &&
      normalizeUsername(current.username) !== normalizeUsername(trimmed) &&
      rowPasswords.has(id)
    ) {
      if (globalThis.crypto?.getRandomValues) {
        rowPasswords.set(id, randomInitialPassword());
      } else {
        rowPasswords.delete(id);
      }
      passwordVersion.value += 1;
    }

    // Any identifier edit unconditionally invalidates prior preflight status.
    if (field === 'username' || field === 'email' || field === 'student_no') {
      preflightChecked.value = false;
      if (dbConflicts.value.has(id)) {
        const nextConflicts = new Map(dbConflicts.value);
        nextConflicts.delete(id);
        dbConflicts.value = nextConflicts;
      }
    }

    result.invalidateOnDraftChange();
    draftRevision.value += 1;
  }

  function removePreviewRow(id: number) {
    if (busy.value) return;
    manualPasswords.delete(id);
    if (rowPasswords.delete(id)) passwordVersion.value += 1;
    users.value = users.value.filter((row) => row.id !== id);
    if (dbConflicts.value.has(id)) {
      const nextConflicts = new Map(dbConflicts.value);
      nextConflicts.delete(id);
      dbConflicts.value = nextConflicts;
    }
    if (users.value.length === 0) {
      visible.value = false;
      manualReady.value = false;
      preflightChecked.value = false;
    }
    result.invalidateOnDraftChange();
    draftRevision.value += 1;
  }

  function removeDbConflictRows(): number {
    if (busy.value || dbConflicts.value.size === 0) return 0;
    const conflictIds = new Set(dbConflicts.value.keys());
    const removed = conflictIds.size;
    for (const id of conflictIds) {
      manualPasswords.delete(id);
      rowPasswords.delete(id);
    }
    passwordVersion.value += 1;
    users.value = users.value.filter((row) => !conflictIds.has(row.id));
    dbConflicts.value = new Map();
    if (users.value.length === 0) {
      visible.value = false;
      manualReady.value = false;
      preflightChecked.value = false;
    }
    result.invalidateOnDraftChange();
    draftRevision.value += 1;
    return removed;
  }

  function deduplicateInternalRows(): number {
    if (busy.value || internalDuplicates.value.size === 0) return 0;
    const seenUsernames = new Set<string>();
    const seenEmails = new Set<string>();
    const seenStudents = new Set<string>();
    const kept: PreviewUser[] = [];
    const removedIds: number[] = [];

    for (const row of users.value) {
      const u = normalizeUsername(row.username);
      const e = normalizeEmail(row.email);
      const s = normalizeStudentNo(row.student_no);
      const dup =
        (u && seenUsernames.has(u)) || (e && seenEmails.has(e)) || (s && seenStudents.has(s));
      if (dup) {
        removedIds.push(row.id);
      } else {
        if (u) seenUsernames.add(u);
        if (e) seenEmails.add(e);
        if (s) seenStudents.add(s);
        kept.push(row);
      }
    }

    if (!removedIds.length) return 0;
    for (const id of removedIds) {
      manualPasswords.delete(id);
      rowPasswords.delete(id);
    }
    passwordVersion.value += 1;
    users.value = kept;
    preflightChecked.value = false;
    if (dbConflicts.value.size > 0) {
      const nextConflicts = new Map(dbConflicts.value);
      for (const id of removedIds) nextConflicts.delete(id);
      dbConflicts.value = nextConflicts;
    }
    result.invalidateOnDraftChange();
    draftRevision.value += 1;
    return removedIds.length;
  }

  function regenerateRowPassword(id: number): boolean {
    if (busy.value || preview.value?.mode !== 'RANDOM_ALPHANUMERIC_10') return false;
    if (!users.value.some((row) => row.id === id)) return false;
    try {
      rowPasswords.set(id, randomInitialPassword());
      passwordVersion.value += 1;
      result.invalidateOnDraftChange();
      draftRevision.value += 1;
      return true;
    } catch (reason) {
      notify.error(reason instanceof Error ? reason.message : '无法刷新随机密码。');
      return false;
    }
  }

  function regenerateAllPasswords(): boolean {
    if (busy.value || preview.value?.mode !== 'RANDOM_ALPHANUMERIC_10' || !users.value.length)
      return false;
    if (!assignRandomPasswords(users.value, false)) return false;
    result.invalidateOnDraftChange();
    draftRevision.value += 1;
    return true;
  }

  function prepareRetryRandomPasswords(): boolean {
    if (
      busy.value ||
      runState.value.phase !== 'halted' ||
      preview.value?.mode !== 'RANDOM_ALPHANUMERIC_10' ||
      !retryableRows.value.length
    )
      return false;
    if (!globalThis.crypto?.getRandomValues) {
      notify.error('浏览器无法安全生成随机密码。');
      return false;
    }
    rowPasswords.clear();
    for (const row of retryableRows.value) {
      rowPasswords.set(row.id, randomInitialPassword());
    }
    previewPasswordsExpired.value = false;
    passwordVersion.value += 1;
    result.invalidateOnDraftChange();
    draftRevision.value += 1;
    startHaltedPreviewTimer();
    notify.info(
      `已为 ${retryableRows.value.length} 行待重试账号重新生成随机密码，请重新核对或导出。`,
    );
    return true;
  }

  async function parseFiles(options: BulkPolicyOptions) {
    if (
      !selectedFiles.value.length ||
      parsing.value ||
      busy.value ||
      options.mode === 'MANUAL_PER_ROW'
    )
      return;
    parsing.value = true;
    validation.value = '';
    const files = [...selectedFiles.value];
    const attempt = revision;
    try {
      const drafts: DraftUser[] = [];
      for (const file of files) {
        try {
          drafts.push(...(await parseUserWorkbook(file)));
        } catch (reason) {
          if (attempt !== revision) return;
          const msg = `${file.name}：${reason instanceof Error ? reason.message : '解析失败。'}`;
          validation.value = msg;
          invalidateDraftForInputError(msg);
          notify.error(msg);
          return;
        }
      }
      if (attempt !== revision || !permits('user:create')) return;
      if (drafts.length > maxBatchUsers) {
        const msg = `合并后的文件共 ${drafts.length} 行，超过每批 ${maxBatchUsers} 行的上限。`;
        validation.value = msg;
        invalidateDraftForInputError(msg);
        notify.error(msg);
        return;
      }
      if (drafts.length === 0) {
        const msg = '工作簿中没有可导入的用户数据。';
        validation.value = msg;
        invalidateDraftForInputError(msg);
        notify.error(msg);
        return;
      }
      clear();
      draftSource = 'file';
      const rows = drafts.map((row) => ({ ...row, id: nextRowId++ }));
      if (!setDraftRows(rows, options, { preservePasswords: false })) return;
      uploadedFiles.value = files;
      selectedFiles.value = [];
    } finally {
      parsing.value = false;
    }
  }

  async function exportDraftExcel(): Promise<boolean> {
    const options = preview.value;
    if (
      !options ||
      options.mode !== 'RANDOM_ALPHANUMERIC_10' ||
      !users.value.length ||
      Boolean(draftActionError.value) ||
      busy.value ||
      exportingDraft.value ||
      checkingConflicts.value ||
      runState.value.phase === 'halted' ||
      !permits('user:create')
    )
      return false;

    const actorSnapshot = user.value;
    const attempt = revision;
    const snapshotDraftRev = draftRevision.value;
    const snapshotRows = users.value.map((row) => ({ ...row }));
    const snapshotPolicy = { ...options };

    const isDraftValid = () =>
      !disposed &&
      attempt === revision &&
      draftRevision.value === snapshotDraftRev &&
      !draftActionError.value &&
      !busy.value &&
      runState.value.phase !== 'halted' &&
      user.value === actorSnapshot &&
      hasAdminPermission(user.value, 'user:create');

    exportingDraft.value = true;
    try {
      const xlsx = await import('xlsx');
      if (!isDraftValid()) return false;
      const account = unwrap(await client.GET('/api/users/me', { cache: 'no-store' }));
      if (!isDraftValid()) return false;
      if (
        !account ||
        account.id !== actorSnapshot?.id ||
        !hasAdminPermission(account, 'user:create')
      ) {
        clear();
        notify.error('当前会话没有权限导出草稿。');
        return false;
      }
      const rows: string[][] = [
        [
          '状态',
          '用户名',
          '随机初始密码（未创建草稿）',
          '昵称',
          '学号',
          '邮箱',
          '到期时间',
          '首次改密',
        ],
      ];
      for (const row of snapshotRows) {
        const pwd = rowPasswords.get(row.id);
        if (!pwd) {
          notify.error('草稿随机密码已失效，请重新生成后再导出。');
          return false;
        }
        rows.push([
          '未创建（草稿）',
          excelAccountText(row.username),
          excelAccountText(pwd),
          excelAccountText(row.nickname ?? ''),
          excelAccountText(row.student_no ?? ''),
          excelAccountText(row.email ?? ''),
          snapshotPolicy.expiryText,
          snapshotPolicy.firstChange ? '需要' : '无需',
        ]);
      }
      const workbook = xlsx.utils.book_new();
      xlsx.utils.book_append_sheet(workbook, xlsx.utils.aoa_to_sheet(rows), '待导入草稿');
      const bytes: ArrayBuffer = xlsx.write(workbook, { bookType: 'xlsx', type: 'array' });
      if (!isDraftValid()) return false;
      downloadExcel(bytes, '待导入账号与随机密码_草稿.xlsx');
      lastExportedRevision.value = snapshotDraftRev;
      notify.success(`已导出 ${snapshotRows.length} 条待导入草稿（尚未创建账号）。`);
      return true;
    } catch (reason) {
      if (isAuthHandled(reason)) return false;
      if (attempt === revision) {
        clear();
        notify.error('未能确认当前授权或完成草稿导出。');
      }
      return false;
    } finally {
      exportingDraft.value = false;
    }
  }

  function buildPreflightPayload(rows: readonly FrozenRowMeta[]) {
    return {
      items: rows.map((row) => ({
        username: row.username,
        ...(row.email ? { email: row.email } : {}),
        ...(row.student_no ? { student_no: row.student_no } : {}),
      })),
    };
  }

  function mapDbConflicts(
    rows: readonly { id: number; username: string; email?: string; student_no?: string }[],
    response: {
      existing_usernames: string[];
      existing_emails: string[];
      existing_student_nos: string[];
    },
  ): Map<number, ConflictField[]> {
    const existingUsers = new Set(response.existing_usernames.map(normalizeUsername));
    const existingEmails = new Set(
      response.existing_emails.map((v) => normalizeEmail(v)).filter((v): v is string => !!v),
    );
    const existingStudents = new Set(
      response.existing_student_nos
        .map((v) => normalizeStudentNo(v))
        .filter((v): v is string => !!v),
    );

    const conflicts = new Map<number, ConflictField[]>();
    for (const row of rows) {
      const fields: ConflictField[] = [];
      if (existingUsers.has(normalizeUsername(row.username))) fields.push('username');
      const email = normalizeEmail(row.email);
      if (email && existingEmails.has(email)) fields.push('email');
      const studentNo = normalizeStudentNo(row.student_no);
      if (studentNo && existingStudents.has(studentNo)) fields.push('student_no');
      if (fields.length > 0) conflicts.set(row.id, fields);
    }
    return conflicts;
  }

  function buildFrozenRows(rows: readonly PreviewUser[]): FrozenRowMeta[] {
    return rows.map((row) => ({
      id: row.id,
      username: normalizeUsername(row.username),
      nickname: row.nickname?.trim() || undefined,
      email: normalizeEmail(row.email),
      student_no: normalizeStudentNo(row.student_no),
    }));
  }

  async function runPreflight(): Promise<boolean> {
    if (busy.value || checkingConflicts.value || !permits('user:create')) return false;
    if (batchError.value || expiryInvalid.value) {
      notify.error(batchError.value || '过期时间无效，请先修正。');
      return false;
    }
    const actorSnapshot = user.value;
    const attempt = revision;
    const snapshotDraftRev = draftRevision.value;
    const frozenRows = buildFrozenRows(users.value);

    const isCheckAlive = () =>
      !disposed &&
      attempt === revision &&
      draftRevision.value === snapshotDraftRev &&
      user.value === actorSnapshot &&
      hasAdminPermission(user.value, 'user:create');

    checkingConflicts.value = true;
    try {
      const checkRes = await checkImportUsers(buildPreflightPayload(frozenRows), client);
      if (!isCheckAlive()) return false;
      const conflicts = mapDbConflicts(frozenRows, checkRes);
      dbConflicts.value = conflicts;
      preflightChecked.value = true;
      if (conflicts.size > 0) {
        notify.warn(`检测到 ${conflicts.size} 行与库中已有账号冲突，请修改或移除后再导入。`);
        return false;
      }
      notify.success(`全量冲突预检通过（共 ${frozenRows.length} 行，无库内冲突）。`);
      return true;
    } catch (reason) {
      if (isAuthHandled(reason)) return false;
      const msg = describeImportError(reason, '冲突预检失败，请稍后重试。');
      if (isCheckAlive() && msg) {
        error.value = msg;
        notify.error(msg);
      }
      return false;
    } finally {
      checkingConflicts.value = false;
    }
  }

  async function save(custom: string, targetRowIds?: readonly number[]) {
    const options = preview.value;
    const targetRows = targetRowIds
      ? users.value.filter((row) => targetRowIds.includes(row.id))
      : users.value;

    if (
      !options ||
      !visible.value ||
      !targetRows.length ||
      targetRows.length > maxBatchUsers ||
      busy.value ||
      exportingDraft.value ||
      checkingConflicts.value ||
      expiryInvalid.value ||
      Boolean(inputError.value) ||
      (!targetRowIds && (unknownOutcome.value || dbConflicts.value.size > 0)) ||
      (options.mode === 'MANUAL_PER_ROW' && !manualReady.value) ||
      !permits('user:create')
    )
      return;

    const targetDupes = findInternalDuplicates(targetRows);
    if (targetDupes.size > 0 || batchError.value) {
      const msg = batchError.value || '批内存在重复用户名、邮箱或学号，请先处理。';
      error.value = msg;
      notify.error(msg);
      return;
    }
    if (options.mode === 'RANDOM_ALPHANUMERIC_10') {
      if (!targetRows.every((row) => rowPasswords.has(row.id))) {
        error.value = '随机初始密码状态不完整或已过期，请重新生成后再导入。';
        notify.error(error.value);
        return;
      }
    }
    if (options.mode === 'MANUAL_PER_ROW') {
      if (!targetRows.every((row) => manualPasswords.has(row.id))) {
        error.value = '手动密码已清空。';
        notify.error(error.value);
        return;
      }
    }

    clearHaltedPreviewTimer();
    previewPasswordsExpired.value = false;

    const actorSnapshot: AuthUser | null = user.value;
    const baseRevision = revision;
    const runRevision = ++activeRunRevision;
    const snapshotDraftRev = draftRevision.value;
    // Immutable non-secret execution snapshot (zero plaintext stored in snapshot)
    const frozenRows = buildFrozenRows(targetRows);
    const frozenPolicy = {
      mode: options.mode,
      expiryIso: options.expiry?.toISOString(),
      expiryText: options.expiryText,
      firstChange: options.firstChange,
    };
    const secretBox = { value: options.mode === 'CUSTOM_UNIFORM' ? custom : '' };
    activeCustomSecretBox = secretBox;

    const isRunAlive = () =>
      !disposed &&
      baseRevision === revision &&
      runRevision === activeRunRevision &&
      draftRevision.value === snapshotDraftRev &&
      user.value === actorSnapshot &&
      user.value?.id === actorSnapshot?.id &&
      hasAdminPermission(user.value, 'user:create');

    const totalChunks = Math.ceil(frozenRows.length / importChunkSize);
    const initialStatuses: Record<number, RowRunStatus> = {};
    for (const row of frozenRows) initialStatuses[row.id] = 'pending';

    runState.value = {
      active: true,
      phase: 'preflight',
      totalRows: frozenRows.length,
      totalChunks,
      completedChunks: 0,
      currentChunk: 0,
      createdCount: 0,
      failedCount: 0,
      unknownCount: 0,
      unsubmittedCount: 0,
      haltReason: '',
      rowStatuses: initialStatuses,
    };
    dbConflicts.value = new Map();
    unknownOutcome.value = false;

    const markRange = (startIndex: number, endIndex: number, status: RowRunStatus) => {
      const nextStatuses = { ...runState.value.rowStatuses };
      for (let i = startIndex; i < endIndex; i += 1) {
        const row = frozenRows[i];
        if (row) nextStatuses[row.id] = status;
      }
      runState.value = { ...runState.value, rowStatuses: nextStatuses };
    };

    const recountStatuses = () => {
      let createdCount = 0;
      let failedCount = 0;
      let unknownCount = 0;
      let unsubmittedCount = 0;
      for (const row of frozenRows) {
        const status = runState.value.rowStatuses[row.id];
        if (status === 'created') createdCount += 1;
        else if (status === 'failed') failedCount += 1;
        else if (status === 'unknown') unknownCount += 1;
        else if (status === 'unsubmitted') unsubmittedCount += 1;
      }
      runState.value = {
        ...runState.value,
        createdCount,
        failedCount,
        unknownCount,
        unsubmittedCount,
      };
    };

    const haltUnknownChunk = (start: number, end: number, reason: string) => {
      markRange(start, end, 'unknown');
      if (end < frozenRows.length) markRange(end, frozenRows.length, 'unsubmitted');
      if (frozenPolicy.mode === 'RANDOM_ALPHANUMERIC_10') {
        for (let i = start; i < end; i += 1) {
          const row = frozenRows[i];
          if (row) rowPasswords.delete(row.id);
        }
        passwordVersion.value += 1;
      }
      recountStatuses();
      unknownOutcome.value = true;
      runState.value = {
        ...runState.value,
        active: false,
        phase: 'halted',
        haltReason: reason,
      };
    };

    await run(async () => {
      try {
        // Step 1: Full read-only preflight check (whitelisted identifiers only, HTTP 200)
        const preflightRes = await checkImportUsers(buildPreflightPayload(frozenRows), client);
        if (!isRunAlive()) return;
        const conflicts = mapDbConflicts(frozenRows, preflightRes);
        dbConflicts.value = conflicts;
        preflightChecked.value = true;
        if (conflicts.size > 0) {
          const msg = `全量冲突预检发现 ${conflicts.size} 行与库中已有账号冲突，未创建任何账号，请修改或移除冲突行后再导入。`;
          runState.value = {
            ...emptyRunState(),
            haltReason: msg,
          };
          notify.warn(msg);
          return;
        }

        // Step 2: Initialize confirmed result accumulator and execute sequential 100-item chunks
        if (!result.beginRun(actorSnapshot, frozenPolicy.mode === 'RANDOM_ALPHANUMERIC_10')) {
          return;
        }
        runState.value = { ...runState.value, phase: 'importing' };

        let halted = false;
        for (let chunkIndex = 0; chunkIndex < totalChunks; chunkIndex += 1) {
          const start = chunkIndex * importChunkSize;
          const end = Math.min(start + importChunkSize, frozenRows.length);
          const slice = frozenRows.slice(start, end);

          // Re-validate active session, permission, and revision BEFORE every chunk
          if (!isRunAlive()) {
            markRange(start, frozenRows.length, 'unsubmitted');
            recountStatuses();
            return;
          }

          runState.value = { ...runState.value, currentChunk: chunkIndex + 1 };

          // Read credentials on demand from clearable credential stores (never from frozen snapshot)
          const chunkNames: string[] = [];
          const chunkRandomMap = new Map<string, string>();
          let missingCredentialReason = '';
          const items = slice.map((row) => {
            chunkNames.push(row.username);
            const baseItem = {
              username: row.username,
              ...(row.nickname ? { nickname: row.nickname } : {}),
              ...(row.email ? { email: row.email } : {}),
              ...(row.student_no ? { student_no: row.student_no } : {}),
            };
            if (frozenPolicy.mode === 'MANUAL_PER_ROW') {
              const pwd = manualPasswords.get(row.id);
              if (!pwd) {
                missingCredentialReason = '手动密码已清空。';
                return baseItem;
              }
              return { ...baseItem, password: pwd };
            }
            if (frozenPolicy.mode === 'RANDOM_ALPHANUMERIC_10') {
              const pwd = rowPasswords.get(row.id);
              if (!pwd) {
                missingCredentialReason = '随机初始密码已清空。';
                return baseItem;
              }
              chunkRandomMap.set(row.username, pwd);
              return { ...baseItem, password: pwd };
            }
            return baseItem;
          });

          const uniformSecret =
            frozenPolicy.mode === 'CUSTOM_UNIFORM' ? secretBox.value : undefined;
          if (
            !missingCredentialReason &&
            frozenPolicy.mode === 'CUSTOM_UNIFORM' &&
            !uniformSecret
          ) {
            missingCredentialReason = '统一初始密码已清空。';
          }
          if (missingCredentialReason) {
            markRange(start, frozenRows.length, 'unsubmitted');
            recountStatuses();
            halted = true;
            runState.value = {
              ...runState.value,
              active: false,
              phase: 'halted',
              haltReason: missingCredentialReason,
            };
            break;
          }

          try {
            const { status, data: response } = await importUsersWithStatus(
              {
                items,
                default_expire_at: frozenPolicy.expiryIso,
                need_change_password: frozenPolicy.firstChange,
                initial_password_mode: frozenPolicy.mode,
                ...(uniformSecret ? { initial_password: uniformSecret } : {}),
              },
              client,
            );

            // Re-validate AFTER chunk response arrives (suppress late response on invalidation/unload)
            if (!isRunAlive()) return;

            // Strictly require HTTP 201 AND identity-matched confirmation
            const confirmed =
              status === 201
                ? result.appendChunk(
                    chunkNames,
                    response,
                    frozenPolicy.mode === 'RANDOM_ALPHANUMERIC_10' ? chunkRandomMap : undefined,
                  )
                : null;

            if (!confirmed) {
              const reason =
                status !== 201
                  ? `第 ${chunkIndex + 1}/${totalChunks} 片返回非预期状态码 HTTP ${status}，无法核实是否已创建，已停止后续分片。`
                  : `第 ${chunkIndex + 1}/${totalChunks} 片返回结果无法核对，已停止后续分片。请核对账号状态后再处理。`;
              haltUnknownChunk(start, end, reason);
              halted = true;
              break;
            }

            // Confirmed 201 -> promote chunk rows and clear their draft password copies
            markRange(start, end, 'created');
            if (frozenPolicy.mode === 'RANDOM_ALPHANUMERIC_10') {
              for (const row of slice) rowPasswords.delete(row.id);
              passwordVersion.value += 1;
            }
            recountStatuses();
            runState.value = {
              ...runState.value,
              completedChunks: chunkIndex + 1,
            };
          } catch (chunkReason) {
            if (!isRunAlive() || isAuthHandled(chunkReason)) return;
            if (chunkReason instanceof ApiError && chunkReason.status === 401) {
              formatAdminError(chunkReason);
              return;
            }
            if (
              chunkReason instanceof ApiError &&
              chunkReason.code === 'INITIAL_PASSWORD_MODE_UNAVAILABLE'
            ) {
              unavailable.value = true;
            }
            const isDefiniteRejection =
              chunkReason instanceof ApiError &&
              chunkReason.status >= 400 &&
              chunkReason.status < 500 &&
              chunkReason.status !== 408;

            if (isDefiniteRejection) {
              markRange(start, end, 'failed');
              if (end < frozenRows.length) markRange(end, frozenRows.length, 'unsubmitted');
              recountStatuses();
              halted = true;
              const detail = describeImportError(chunkReason, `HTTP ${chunkReason.status}`);
              runState.value = {
                ...runState.value,
                active: false,
                phase: 'halted',
                haltReason: `第 ${chunkIndex + 1}/${totalChunks} 片导入失败（${detail}），已停止后续分片。`,
              };
            } else {
              haltUnknownChunk(
                start,
                end,
                `第 ${chunkIndex + 1}/${totalChunks} 片响应超时或服务端异常，无法确认是否已创建，已停止后续分片。`,
              );
              halted = true;
            }
            break;
          }
        }

        if (!isRunAlive()) return;

        // Finalize confirmed result (starts 5-minute TTL on BOTH full completion AND partial halt)
        if (runState.value.createdCount > 0) {
          result.finalizeRun();
        } else {
          result.clear();
        }

        if (!halted) {
          runState.value = {
            ...runState.value,
            active: false,
            phase: 'completed',
          };
          clearHaltedPreviewTimer();
          rowPasswords.clear();
          passwordVersion.value += 1;
          visible.value = false;
          users.value = [];
          preview.value = undefined;
          draftSource = null;
          preflightChecked.value = false;
          dbConflicts.value = new Map();
          uploadedFiles.value = [];
          lastExportedRevision.value = null;
          notify.success(`已创建 ${runState.value.createdCount} 名用户。`);
        } else {
          // Ensure remaining halted preview passwords always obey the 5-minute TTL (even when createdCount === 0)
          startHaltedPreviewTimer();
          notify.error(runState.value.haltReason);
        }
      } catch (reason) {
        if (!isRunAlive()) return;
        if (runState.value.phase === 'preflight') {
          runState.value = emptyRunState();
        }
        if (reason instanceof ApiError && reason.code === 'INITIAL_PASSWORD_MODE_UNAVAILABLE') {
          unavailable.value = true;
        }
        throw reason;
      } finally {
        secretBox.value = '';
        if (activeCustomSecretBox === secretBox) activeCustomSecretBox = null;
        if (baseRevision === revision) {
          manualPasswords.clear();
          manualReady.value = false;
          if (runState.value.active) {
            runState.value = { ...runState.value, active: false };
          }
        }
      }
    });

    if (baseRevision !== revision) {
      error.value = '';
    } else if (error.value && runState.value.phase === 'idle') {
      notify.error(error.value);
    }
  }

  async function retryRemaining(custom: string) {
    const ids = retryableRowIds.value;
    if (!ids.length || busy.value) return;
    if (preview.value?.mode === 'RANDOM_ALPHANUMERIC_10' && !retryRandomPasswordsReady.value) {
      notify.error('待重试行的随机密码已清理，请先点击「为待重试行重新生成随机密码」。');
      return;
    }
    const keepSet = new Set(ids);
    for (const row of users.value) {
      if (!keepSet.has(row.id)) {
        rowPasswords.delete(row.id);
        manualPasswords.delete(row.id);
      }
    }
    passwordVersion.value += 1;
    users.value = users.value.filter((row) => keepSet.has(row.id));
    unknownOutcome.value = false;
    draftRevision.value += 1;
    await save(custom, ids);
  }

  async function retryManualWithPasswords(passwordsText: string): Promise<boolean> {
    if (
      busy.value ||
      expiryInvalid.value ||
      runState.value.phase !== 'halted' ||
      preview.value?.mode !== 'MANUAL_PER_ROW' ||
      !permits('user:create')
    )
      return false;
    const targets = retryableRows.value;
    if (!targets.length) return false;

    const lines = splitGeneratorColumn(passwordsText);
    if (lines.length !== targets.length) {
      notify.error(
        `请按顺序输入 ${targets.length} 行密码（当前输入了 ${lines.length} 行），每行对应一个待重试账号。`,
      );
      return false;
    }
    const bound = new Map<number, string>();
    for (let index = 0; index < targets.length; index += 1) {
      const target = targets[index];
      const password = lines[index] ?? '';
      const passwordError = validateManualPassword(password);
      if (!target || passwordError) {
        notify.error(
          `第 ${index + 1} 行（${target?.username ?? ''}）${passwordError ?? '缺少密码'}。`,
        );
        return false;
      }
      bound.set(target.id, password);
    }

    manualPasswords.clear();
    for (const [id, pwd] of bound) manualPasswords.set(id, pwd);
    manualReady.value = true;
    await retryRemaining('');
    return true;
  }

  function closePreview() {
    if (!busy.value) clear();
  }

  return {
    selectedFiles,
    uploadedFiles,
    users,
    parsing,
    validation,
    inputError,
    expiryInvalid,
    visible,
    result,
    preview,
    busy,
    error,
    batchError,
    draftActionError,
    rowFormatErrors,
    internalDuplicates,
    dbConflicts,
    preflightChecked,
    checkingConflicts,
    unavailable,
    unknownOutcome,
    manualReady,
    draftRevision,
    lastExportedRevision,
    exportStale,
    exportingDraft,
    hasDraftPasswords,
    previewPasswordsExpired,
    retryRandomPasswordsReady,
    runState,
    retryableRows,
    retryableRowIds,
    getRowPassword,
    previewGenerator,
    updatePolicy,
    editRowField,
    removePreviewRow,
    removeDbConflictRows,
    deduplicateInternalRows,
    regenerateRowPassword,
    regenerateAllPasswords,
    prepareRetryRandomPasswords,
    parseFiles,
    exportDraftExcel,
    runPreflight,
    save,
    retryRemaining,
    retryManualWithPasswords,
    closePreview,
    clear,
  };
}
