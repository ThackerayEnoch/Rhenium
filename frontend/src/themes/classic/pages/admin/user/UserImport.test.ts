import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, nextTick, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import { createAuthSession } from '@/features/auth/session';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { utils, write } from 'xlsx';
import type { UserImport as ImportRequest } from '@/features/admin/api';
import UserImport from './UserImport.vue';

const fetchResponse = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});

const actor = {
  id: 8,
  username: 'operator',
  nickname: '操作员',
  password_initialized: true,
  roles: [],
  perms: ['user:create'],
};

let app: App | undefined;
let root: HTMLElement | undefined;

afterEach(() => {
  app?.unmount();
  root?.remove();
  fetchResponse.mockReset();
  vi.useRealTimers();
  vi.unstubAllEnvs();
  vi.restoreAllMocks();
});

afterAll(() => vi.unstubAllGlobals());

function emptyPreflight() {
  return Response.json({
    code: 'OK',
    data: { existing_usernames: [], existing_emails: [], existing_student_nos: [] },
  });
}

async function mountImport() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/', component: UserImport }],
  });
  await router.push('/');
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = actor;
  root = document.createElement('div');
  document.body.append(root);
  app = createApp({ render: () => h(UserImport) })
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, auth);
  const notice = vi.spyOn(app.config.globalProperties.$toast, 'add');
  app.mount(root);
  return { page: root, router, auth, notice };
}

function button(label: string, container: ParentNode = document) {
  const control = container.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`);
  if (!control) throw new Error(`Missing button ${label}`);
  return control;
}

async function choose(label: string) {
  document.querySelector<HTMLElement>('#import-user-mode')?.click();
  const option = await vi.waitFor(() => {
    const match = [...document.querySelectorAll('[role="option"]')].find(
      (item) => item.textContent?.trim() === label,
    );
    if (!match) throw new Error(`Missing workbook mode ${label}`);
    return match;
  });
  option.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
  await nextTick();
}

function fill(selector: string, text: string) {
  const input = document.querySelector<HTMLInputElement>(selector);
  if (!input) throw new Error(`Missing input ${selector}`);
  input.value = text;
  input.dispatchEvent(new Event('input', { bubbles: true }));
  return input;
}

function workbook(filename = 'accounts.xlsx', usernames: string | string[] = '001234') {
  const list = Array.isArray(usernames) ? usernames : [usernames];
  const book = utils.book_new();
  utils.book_append_sheet(
    book,
    utils.aoa_to_sheet([
      ['旧模板'],
      [],
      [],
      [],
      [],
      ...list.map((username) => ['', username, '甲', '课程']),
    ]),
    '用户',
  );
  const bytes: ArrayBuffer = write(book, { bookType: 'xlsx', type: 'array' });
  return new File([bytes], filename, { lastModified: 1 });
}

function selectWorkbook(page: HTMLElement, ...files: File[]) {
  const input = page.querySelector('input[type="file"]');
  if (!input) throw new Error('Missing workbook input');
  Object.defineProperty(input, 'files', {
    value: files.length ? files : [workbook()],
    configurable: true,
  });
  input.dispatchEvent(new Event('change', { bubbles: true }));
}

function captureSubmissions(statuses: number[]) {
  const bodies: ImportRequest[] = [];
  fetchResponse.mockImplementation(async (request) => {
    const path = new URL(request.url).pathname;
    if (path === '/api/admin/users/import/check') return emptyPreflight();
    expect(path).toBe('/api/admin/users/import');
    const body: ImportRequest = await request.json();
    bodies.push(body);
    const status = statuses[bodies.length - 1] ?? 201;
    if (status !== 201) return Response.json({ code: 'VALIDATION_FAILED' }, { status });
    return Response.json(
      {
        code: 'OK',
        data: {
          created_count: body.items.length,
          items: body.items.map(({ username, nickname }, index) => ({
            user: { id: index + 32, username, nickname, password_initialized: false },
          })),
        },
      },
      { status: 201 },
    );
  });
  return bodies;
}

const dialog = () => document.querySelector('[role="dialog"]');

function pendingRows(page: HTMLElement) {
  const heading = [...page.querySelectorAll('h5')].find(
    (item) => item.textContent === '待解析文件',
  );
  return Array.from(heading?.nextElementSibling?.children ?? []);
}

async function expectPending(page: HTMLElement, names: string[]) {
  await nextTick();
  await vi.waitFor(() =>
    expect(pendingRows(page).map((row) => row.firstElementChild?.textContent)).toEqual(names),
  );
}

function removePending(page: HTMLElement, index: number) {
  const row = pendingRows(page)[index];
  if (!row) throw new Error(`Missing pending workbook at ${index}`);
  button('移除', row).click();
}

async function expectPreview(page: HTMLElement, usernames: string[]) {
  await nextTick();
  const parse = button('解析文件', page);
  await vi.waitFor(() => expect(parse.disabled).toBe(false));
  parse.click();
  await vi.waitFor(() => {
    expect(
      Array.from(page.querySelectorAll('tbody tr'), (row) =>
        row.querySelectorAll('td')[1]?.textContent?.trim(),
      ),
    ).toEqual(usernames);
  });
}

it('separates policy settings from the FileUpload header with no per-row mode', async () => {
  const { page } = await mountImport();
  const policySection = page.querySelector<HTMLElement>('section[aria-label="导入策略设置"]');
  if (!policySection) throw new Error('Missing dedicated policy settings section');
  const select = policySection.querySelector<HTMLElement>('#import-user-mode');
  if (!select) throw new Error('Missing workbook mode Select');
  expect(policySection.querySelector('.p-datepicker #bulk-user-expiry')).toBeTruthy();

  // Policy controls MUST NOT be crowded inside PrimeVue FileUpload
  expect(page.querySelector('.p-fileupload #import-user-mode')).toBeNull();
  expect(page.querySelector('.p-fileupload #bulk-user-expiry')).toBeNull();
  expect(page.querySelector('.p-fileupload button[aria-label="选择文件"]')).toBeTruthy();
  expect(
    page.querySelector<HTMLButtonElement>('.p-fileupload button[aria-label="解析文件"]')?.disabled,
  ).toBe(true);
  expect(page.querySelector('.p-fileupload button[aria-label="清空文件"]')).toBeTruthy();

  select.click();
  await vi.waitFor(() => {
    expect(
      [...document.querySelectorAll('[role="option"]')].map((item) => item.textContent?.trim()),
    ).toEqual(['逐人随机密码', '固定初始密码', '自定义统一密码']);
  });
});

it('rejects an impossible typed date and retries the corrected instant in OWNER_DEFAULT mode without leaking credentials', async () => {
  vi.stubEnv('TZ', 'Asia/Shanghai');
  vi.setSystemTime(new Date(2092, 1, 29, 9));
  const bodies = captureSubmissions([400, 201]);
  const { page } = await mountImport();
  expect(page.querySelector<HTMLInputElement>('#bulk-user-expiry')?.value).toBe('2096/02/29');

  await choose('固定初始密码');
  expect(page.textContent).toContain('本页不展示或导出默认密码');
  selectWorkbook(page);
  const parse = button('解析文件', page);
  await vi.waitFor(() => expect(parse.disabled).toBe(false));
  const input = fill('#bulk-user-expiry', '2100/02/29');
  input.dispatchEvent(new FocusEvent('blur'));
  await vi.waitFor(() => expect(parse.disabled).toBe(true));
  expect(input.value).toBe('2100/02/29');
  parse.click();
  expect(page.querySelector('tbody tr')).toBeNull();
  expect(bodies).toHaveLength(0);

  fill('#bulk-user-expiry', '2096/02/29');
  await vi.waitFor(() => expect(parse.disabled).toBe(false));
  parse.click();
  await vi.waitFor(() =>
    expect(page.textContent).toContain('2096-02-29 00:00 Asia/Shanghai (UTC+08:00)'),
  );
  expect(page.querySelector('button[aria-label="导出待导入草稿 Excel"]')).toBeNull();

  button('确认导入', page).click();
  await vi.waitFor(() => expect(bodies).toHaveLength(1));
  await vi.waitFor(() => expect(button('仅重试失败与未提交行（1 人）', page)).toBeTruthy());
  vi.setSystemTime(new Date(2093, 1, 12));
  button('仅重试失败与未提交行（1 人）', page).click();
  await vi.waitFor(() => expect(bodies).toHaveLength(2));
  expect(bodies[0]).toEqual({
    default_expire_at: '2096-02-28T16:00:00.000Z',
    initial_password_mode: 'OWNER_DEFAULT',
    need_change_password: true,
    items: [{ username: '001234', student_no: '001234', nickname: '课程甲' }],
  });
  expect(bodies[1]).toEqual(bodies[0]);
});

it('clears CUSTOM_UNIFORM password input from state and DOM on pagehide, submit, and route switch', async () => {
  const bodies = captureSubmissions([201]);
  const { page, router } = await mountImport();
  await choose('自定义统一密码');
  const password = '#import-uniform-password';
  await vi.waitFor(() =>
    expect(page.querySelector<HTMLInputElement>(password)?.type).toBe('password'),
  );
  fill(password, 'Workbook-Pagehide8!');
  expect(page.querySelector<HTMLInputElement>(password)?.value).toBe('Workbook-Pagehide8!');

  // Firing pagehide immediately clears state and remounts/wipes the DOM password input
  window.dispatchEvent(new Event('pagehide'));
  await nextTick();
  expect(page.querySelector<HTMLInputElement>(password)?.value).toBe('');

  fill(password, 'Workbook-Fixture8!');
  selectWorkbook(page);
  fill('#bulk-user-expiry', '');
  const parse = button('解析文件', page);
  await vi.waitFor(() => expect(parse.disabled).toBe(false));
  parse.click();
  await vi.waitFor(() => expect(page.textContent).toContain('长期有效'));
  expect(page.textContent).not.toContain('Workbook-Fixture8!');
  expect(page.querySelector('button[aria-label="导出待导入草稿 Excel"]')).toBeNull();

  button('确认导入', page).click();
  await vi.waitFor(() => expect(bodies).toHaveLength(1));
  expect(bodies[0]).toMatchObject({
    initial_password_mode: 'CUSTOM_UNIFORM',
    initial_password: 'Workbook-Fixture8!',
  });
  expect(bodies[0]?.default_expire_at).toBeUndefined();
  expect(page.querySelector<HTMLInputElement>(password)?.value).toBe('');

  await router.push('/?mode=generate');
  await vi.waitFor(() =>
    expect(page.querySelector('#generate-user-mode')?.textContent).toContain('随机生成'),
  );
  expect(button('首次登录需要修改密码', page).getAttribute('aria-pressed')).toBe('false');
  expect(page.querySelector(password)).toBeNull();
});

it.each([
  { index: 0, keptFile: 'B.xlsx', keptUser: '000202' },
  { index: 1, keptFile: 'A.xlsx', keptUser: '000101' },
])(
  'after switching modes, removes only the selected row and imports $keptFile',
  async ({ index, keptFile, keptUser }) => {
    const bodies = captureSubmissions([201]);
    const { page, router } = await mountImport();
    selectWorkbook(page, workbook('A.xlsx', '000101'));
    await expectPending(page, ['A.xlsx']);
    await router.push('/?mode=generate');
    await nextTick();
    expect(page.querySelector('#generate-user-mode')).toBeTruthy();
    expect(page.querySelector('input[type="file"]')).toBeNull();

    await router.push('/');
    await expectPending(page, ['A.xlsx']);
    selectWorkbook(page, workbook('B.xlsx', '000202'));
    await expectPending(page, ['A.xlsx', 'B.xlsx']);
    removePending(page, index);
    await expectPending(page, [keptFile]);
    await choose('固定初始密码');
    await expectPreview(page, [keptUser]);
    button('确认导入', page).click();
    await vi.waitFor(() => expect(dialog()?.textContent).toContain('已创建 1 名用户。'));
    expect(bodies.map(({ items }) => items.map(({ username }) => username))).toEqual([[keptUser]]);
  },
);

it('synchronizes visible random password preview, draft Excel export, stale tracking, and 250-row chunked import on spreadsheet upload', async () => {
  const createObjectURL = vi.fn(() => 'blob:workbook-draft');
  const revokeObjectURL = vi.fn();
  vi.stubGlobal('URL', Object.assign(URL, { createObjectURL, revokeObjectURL }));
  const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});

  const submitted: ImportRequest[] = [];
  fetchResponse.mockImplementation(async (request) => {
    const path = new URL(request.url).pathname;
    if (path === '/api/users/me') {
      expect(request.cache).toBe('no-store');
      return Response.json({ code: 'OK', data: actor });
    }
    if (path === '/api/admin/users/import/check') return emptyPreflight();
    if (path === '/api/admin/users/import') {
      const body: ImportRequest = await request.json();
      submitted.push(body);
      return Response.json(
        {
          code: 'OK',
          data: {
            created_count: body.items.length,
            items: body.items.map((item, index) => ({
              user: {
                id: submitted.length * 1000 + index + 1,
                username: item.username,
                nickname: item.nickname ?? item.username,
                password_initialized: false,
              },
            })),
          },
        },
        { status: 201 },
      );
    }
    throw new Error(`Unexpected path ${path}`);
  });

  const { page } = await mountImport();
  const listA = Array.from({ length: 150 }, (_, i) => `wb_${String(i + 1).padStart(4, '0')}`);
  const listB = Array.from({ length: 100 }, (_, i) => `wb_${String(i + 151).padStart(4, '0')}`);
  selectWorkbook(page, workbook('part1.xlsx', listA), workbook('part2.xlsx', listB));
  await expectPending(page, ['part1.xlsx', 'part2.xlsx']);
  button('解析文件', page).click();

  await vi.waitFor(() => expect(page.textContent).toContain('共 250 个'));
  expect(page.textContent).not.toContain('按每片');
  expect(page.textContent).not.toContain('跨分片无法整批回滚');
  expect(page.textContent).toContain('首次改密：需要');
  const firstRowPwd = page.querySelector('tbody code')?.textContent?.trim();
  expect(firstRowPwd).toMatch(/^[A-HJ-NP-Za-km-np-z2-9]{10}$/);

  button('导出待导入草稿 Excel', page).click();
  await vi.waitFor(() => {
    expect(dialog()?.textContent).toContain('尚未导入系统');
    expect(dialog()?.textContent).toContain('含明文密码并保存在本地');
  });
  button('确认导出').click();
  await vi.waitFor(() => expect(clickSpy).toHaveBeenCalledTimes(1));

  fill('#bulk-user-expiry', '');
  await vi.waitFor(() => expect(page.textContent).toContain('上次导出的草稿 Excel 已过期'));

  expect(page.textContent).not.toContain('确认分片导入');
  button('确认导入', page).click();
  await vi.waitFor(() => expect(dialog()?.textContent).toContain('已创建 250 名用户。'));
  expect(submitted.map((req) => req.items.length)).toEqual([100, 100, 50]);
  expect(submitted[0]?.need_change_password).toBe(true);
  expect(submitted[0]?.items[0]?.password).toBe(firstRowPwd);

  button('下载随机初始值 Excel').click();
  await vi.waitFor(() => expect(button('确认下载')).toBeTruthy());
  button('确认下载').click();
  await vi.waitFor(() => expect(clickSpy).toHaveBeenCalledTimes(2));
  await vi.waitFor(() =>
    expect(document.querySelector('button[aria-label="下载随机初始值 Excel"]')).toBeNull(),
  );
});

it('flags cross-workbook internal duplicates blocking export, and invalidates prior preview when a merged upload exceeds 2000 rows', async () => {
  const { page } = await mountImport();
  selectWorkbook(
    page,
    workbook('A.xlsx', ['dup_wb_01', 'wb_ok_02']),
    workbook('B.xlsx', ['DUP_WB_01']),
  );
  await expectPending(page, ['A.xlsx', 'B.xlsx']);
  button('解析文件', page).click();

  await vi.waitFor(() => expect(page.textContent).toContain('批内重复 2 行'));
  expect(button('导出待导入草稿 Excel', page).disabled).toBe(true);
  expect(button('确认导入', page).disabled).toBe(true);
  expect(fetchResponse).not.toHaveBeenCalled();

  button('一键去重（保留首行）', page).click();
  await vi.waitFor(() => expect(page.textContent).toContain('共 2 个'));
  expect(button('导出待导入草稿 Excel', page).disabled).toBe(false);

  // Now parse merged workbooks exceeding 2000 rows -> invalidates old valid preview with zero requests
  const half1 = Array.from({ length: 1200 }, (_, i) => `big_${String(i + 1).padStart(4, '0')}`);
  const half2 = Array.from({ length: 801 }, (_, i) => `big_${String(i + 1201).padStart(4, '0')}`);
  selectWorkbook(page, workbook('big1.xlsx', half1), workbook('big2.xlsx', half2));
  await expectPending(page, ['big1.xlsx', 'big2.xlsx']);
  button('解析文件', page).click();
  await vi.waitFor(() => expect(page.textContent).toContain('超过每批 2000'));
  expect(page.querySelectorAll('tbody tr')).toHaveLength(0);
  expect(button('确认导入', page).disabled).toBe(true);
  expect(fetchResponse).not.toHaveBeenCalled();
});

it('surfaces backend 4xx validation message (e.g. CUSTOM_UNIFORM password policy) in toast and halted alert banner', async () => {
  fetchResponse.mockImplementation(async (request) => {
    const path = new URL(request.url).pathname;
    if (path === '/api/admin/users/import/check') return emptyPreflight();
    if (path === '/api/admin/users/import') {
      return Response.json(
        {
          code: 'VALIDATION_FAILED',
          message: '密码长度需为 8 至 64 位，且包含字母和数字',
        },
        { status: 400 },
      );
    }
    throw new Error(`Unexpected path ${path}`);
  });

  const { page, notice } = await mountImport();
  await choose('自定义统一密码');
  await vi.waitFor(() => expect(page.querySelector('#import-uniform-password')).toBeTruthy());
  fill('#import-uniform-password', 'weak1');
  selectWorkbook(page, workbook('weak.xlsx', ['stu_wb_01']));
  await expectPreview(page, ['stu_wb_01']);

  notice.mockClear();
  button('确认导入', page).click();
  await vi.waitFor(() =>
    expect(page.querySelector('[role="alert"]')?.textContent).toContain(
      '密码长度需为 8 至 64 位，且包含字母和数字',
    ),
  );
  expect(page.querySelector('[role="alert"]')?.textContent).not.toContain('请求失败，请稍后重试');
  expect(
    notice.mock.calls.some(([payload]) => {
      const toast = payload as { severity?: string; summary?: string; detail?: string };
      return (
        toast.severity === 'error' &&
        `${toast.summary ?? ''}${toast.detail ?? ''}`.includes(
          '密码长度需为 8 至 64 位，且包含字母和数字',
        )
      );
    }),
  ).toBe(true);
});
