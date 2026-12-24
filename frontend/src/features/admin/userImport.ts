import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, onScopeDispose, ref, watch } from 'vue';
import { importUsers, type UserImport } from './api';
import { ApiError } from '@/api/errors';
import { randomInitialPassword, type BulkMode } from './bulkUserSettings';
import { useBulkUserResult } from './bulkUserResult';
import { useAdminAction, useAdminActor } from './requests';

export const spreadsheetLimit = 5 * 1024 * 1024;
const batchLimit = 500;
type DraftUser = Omit<UserImport['items'][number], 'password'>;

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
    sheetRows: batchLimit + 6,
    cellFormula: false,
    cellHTML: false,
  });
  const sheet = workbook.Sheets[workbook.SheetNames[0] ?? ''];
  const used = sheet?.['!fullref'] ?? sheet?.['!ref'];
  if (!sheet || !used) throw new Error('工作簿没有可用的第一张表。');
  const tail = utils.decode_range(used).e.r;
  if (tail > batchLimit + 4) throw new Error('单个工作表最多导入 500 行。');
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

type PreviewUser = DraftUser & { id: number };

export function useUserImport() {
  const client = useApiClient();
  const selectedFiles = ref<File[]>([]);
  const uploadedFiles = ref<File[]>([]);
  const users = ref<PreviewUser[]>([]);
  const parsing = ref(false);
  const validation = ref('');
  const visible = ref(false);
  const preview = ref<{
    mode: BulkMode;
    expiry: Date | null;
    expiryText: string;
    firstChange: boolean;
  }>();
  const manualPasswords = new Map<number, string>();
  const manualReady = ref(false);
  const unavailable = ref(false);
  const unknownOutcome = ref(false);
  const notify = useNotify();
  const { busy, error, run } = useAdminAction({ notifyError: false });
  const { user, permits } = useAdminActor();
  const result = useBulkUserResult(() => user.value, client);
  let revision = 0;

  function clear() {
    revision += 1;
    manualPasswords.clear();
    manualReady.value = false;
    result.clear();
    users.value = [];
    visible.value = false;
    preview.value = undefined;
    unknownOutcome.value = false;
    validation.value = '';
    error.value = '';
  }

  watch([user, () => permits('user:create')], clear, { flush: 'sync' });
  window.addEventListener('pagehide', clear);
  onScopeDispose(() => {
    window.removeEventListener('pagehide', clear);
    clear();
  });

  const batchError = computed(() => {
    if (!users.value.length || users.value.length > batchLimit) return '每批应包含 1–500 名用户。';
    const names = users.value.map(({ username }) => username.trim().toLowerCase());
    if (names.some((name) => !/^[a-z0-9_]{4,20}$/.test(name)))
      return '用户名须为 4 至 20 位字母、数字或下划线。';
    if (new Set(names).size !== names.length) return '预览中有重复用户名。';
    return '';
  });

  function showPreview(rows: PreviewUser[], options: NonNullable<typeof preview.value>) {
    users.value = rows;
    preview.value = options;
    validation.value = '';
    visible.value = true;
  }

  function previewGenerator(
    columns: { names: string; nicknames: string; passwords: string },
    options: NonNullable<typeof preview.value>,
  ) {
    if (!permits('user:create') || busy.value) return false;
    clear();
    const manual = options.mode === 'MANUAL_PER_ROW';
    try {
      const rows = parseGeneratorLines(
        columns.names,
        columns.nicknames,
        manual ? columns.passwords : undefined,
        (id, password) => manualPasswords.set(id, password),
      );
      manualReady.value = manual;
      showPreview(rows, options);
      return true;
    } catch (reason) {
      manualPasswords.clear();
      notify.error(reason instanceof Error ? reason.message : '无法生成账号预览。');
      return false;
    }
  }

  function removePreviewRow(id: number) {
    if (busy.value) return;
    manualPasswords.delete(id);
    users.value = users.value.filter((row) => row.id !== id);
  }

  async function parseFiles(options: NonNullable<typeof preview.value>) {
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
          validation.value = `${file.name}：${reason instanceof Error ? reason.message : '解析失败。'}`;
          notify.error(validation.value);
          return;
        }
      }
      if (attempt !== revision || !permits('user:create')) return;
      clear();
      showPreview(
        drafts.map((row, index) => ({ ...row, id: index + 1 })),
        options,
      );
      uploadedFiles.value = files;
      selectedFiles.value = [];
    } finally {
      parsing.value = false;
    }
  }

  async function save(custom: string) {
    const options = preview.value;
    if (
      !options ||
      !visible.value ||
      batchError.value ||
      busy.value ||
      unknownOutcome.value ||
      (options.mode === 'MANUAL_PER_ROW' && !manualReady.value) ||
      !permits('user:create')
    )
      return;
    if (options.mode === 'RANDOM_ALPHANUMERIC_10' && !globalThis.crypto?.getRandomValues) {
      error.value = '浏览器无法安全生成随机密码。';
      notify.error(error.value);
      return;
    }
    const attempt = revision;
    let confirmed: Awaited<ReturnType<typeof importUsers>> | undefined;
    const names: string[] = [];
    const ok = await run(async () => {
      try {
        const items = users.value.map(({ id, ...row }) => {
          const username = row.username.trim().toLowerCase();
          names.push(username);
          if (options.mode === 'MANUAL_PER_ROW') {
            const password = manualPasswords.get(id);
            if (!password) throw new Error('手动密码已清空。');
            return { ...row, username, password };
          }
          if (options.mode !== 'RANDOM_ALPHANUMERIC_10') return { ...row, username };
          const password = randomInitialPassword();
          result.rememberRandom(username, password);
          return { ...row, username, password };
        });
        manualPasswords.clear();
        manualReady.value = false;
        confirmed = await importUsers(
          {
            items,
            default_expire_at: options.expiry?.toISOString(),
            need_change_password: options.firstChange,
            initial_password_mode: options.mode,
            ...(options.mode === 'CUSTOM_UNIFORM' ? { initial_password: custom } : {}),
          },
          client,
        );
      } catch (reason) {
        if (attempt === revision) {
          if (reason instanceof ApiError && reason.code === 'INITIAL_PASSWORD_MODE_UNAVAILABLE')
            unavailable.value = true;
          if (!(reason instanceof ApiError) || reason.status >= 500 || reason.status === 408) {
            unknownOutcome.value = true;
          }
        }
        if (reason instanceof ApiError)
          throw new ApiError(
            reason.status,
            reason.code,
            reason.traceId,
            undefined,
            reason.authHandled,
          );
        throw reason;
      } finally {
        if (attempt === revision) {
          manualPasswords.clear();
          manualReady.value = false;
        }
      }
    });
    if (ok && attempt === revision && permits('user:create') && confirmed) {
      if (result.complete(names, confirmed)) {
        notify.success(`已创建 ${names.length} 名用户。`);
        visible.value = false;
        users.value = [];
        preview.value = undefined;
        uploadedFiles.value = [];
      } else {
        unknownOutcome.value = true;
      }
    } else {
      result.discardRandom();
    }
    if (attempt !== revision) {
      error.value = '';
    } else if (unknownOutcome.value) {
      notify.error('未能确认创建结果。请核对账号是否已创建，再开始新的导入。');
    } else if (error.value) {
      notify.error(error.value);
    }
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
    visible,
    result,
    preview,
    busy,
    error,
    batchError,
    unavailable,
    unknownOutcome,
    manualReady,
    previewGenerator,
    removePreviewRow,
    parseFiles,
    save,
    closePreview,
    clear,
  };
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
    if (passwords !== undefined && !password.trim()) throw new Error(`第 ${id} 行缺少密码。`);
    if (rows.length === batchLimit) throw new Error(`第 ${id} 行超过每批 500 个账号的上限。`);
    rows.push({ id, username, nickname });
    if (passwords !== undefined) rememberPassword?.(id, password);
  }
  if (!rows.length) throw new Error('第 1 行缺少用户名，每批至少需要一个账号。');
  return rows;
}
