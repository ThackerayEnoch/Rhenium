import { computed, onScopeDispose, ref, shallowRef } from 'vue';
import { importUsers, type UserImport } from './api';
import { useAdminAction } from './requests';

export const spreadsheetLimit = 5 * 1024 * 1024;
const batchLimit = 500;
type DraftUser = UserImport['items'][number];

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
  const selectedFiles = ref<File[]>([]);
  const uploadedFiles = ref<File[]>([]);
  const users = ref<PreviewUser[]>([]);
  const parsing = ref(false);
  const validation = ref('');
  const visible = ref(false);
  const expireTime = ref<Date | null>(null);
  const generated = shallowRef<Awaited<ReturnType<typeof importUsers>>>();
  const importOptions = ref<Omit<UserImport, 'items'>>({});
  const { busy, error, run } = useAdminAction();
  let active = true;
  onScopeDispose(() => {
    active = false;
    generated.value = undefined;
    users.value = [];
  });

  const batchError = computed(() => {
    if (!users.value.length || users.value.length > batchLimit) return '每批应包含 1–500 名用户。';
    const names = users.value.map(({ username }) => username.trim());
    if (names.some((name) => !name)) return '用户名不能为空。';
    if (new Set(names).size !== names.length) return '预览中有重复用户名。';
    return '';
  });

  function startPreview(drafts: DraftUser[], options: Omit<UserImport, 'items'>) {
    if (!active || busy.value) return;
    users.value = drafts.map((row, index) => ({ ...row, id: index + 1 }));
    importOptions.value = options;
    generated.value = undefined;
    validation.value = '';
    error.value = '';
    visible.value = true;
  }

  async function parseFiles() {
    if (!selectedFiles.value.length || parsing.value) return;
    parsing.value = true;
    validation.value = '';
    const files = [...selectedFiles.value];
    try {
      const drafts: DraftUser[] = [];
      for (const file of files) {
        try {
          drafts.push(...(await parseUserWorkbook(file)));
        } catch (reason) {
          validation.value = `${file.name}：${reason instanceof Error ? reason.message : '解析失败。'}`;
          return;
        }
      }
      if (!active) return;
      startPreview(drafts, {
        default_expire_at: expireTime.value?.toISOString(),
        need_change_password: true,
      });
      uploadedFiles.value = files;
      selectedFiles.value = [];
    } finally {
      if (active) parsing.value = false;
    }
  }

  async function save() {
    if (!visible.value || batchError.value) return;
    const items = users.value.map(({ id: _id, ...row }) => ({
      ...row,
      username: row.username.trim(),
    }));
    let result: Awaited<ReturnType<typeof importUsers>> | undefined;
    if (
      await run(async () => {
        result = await importUsers({ ...importOptions.value, items });
      })
    ) {
      generated.value = result;
      visible.value = false;
      users.value = [];
      uploadedFiles.value = [];
    }
  }

  function closePreview() {
    if (busy.value) return;
    visible.value = false;
    users.value = [];
    error.value = '';
  }

  return {
    selectedFiles,
    uploadedFiles,
    users,
    parsing,
    validation,
    visible,
    expireTime,
    generated,
    busy,
    error,
    batchError,
    startPreview,
    parseFiles,
    save,
    closePreview,
  };
}

export function userGenerationDraft(
  names: string,
  nicknames: string,
  passwords: string,
  manual: boolean,
  needChangePassword: boolean,
  expireTime: Date | null,
): UserImport {
  const nick = nicknames.split(/\r?\n/);
  const pass = passwords.split(/\r?\n/);
  return {
    default_expire_at: expireTime?.toISOString(),
    need_change_password: needChangePassword,
    items: names.split(/\r?\n/).flatMap((line, index) => {
      const username = line.trim();
      if (!username) return [];
      return [
        {
          username,
          nickname: nick[index]?.trim() || undefined,
          password: manual ? pass[index] : undefined,
        },
      ];
    }),
  };
}
