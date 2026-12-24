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

let app: App | undefined;
let root: HTMLElement | undefined;
afterEach(() => {
  app?.unmount();
  root?.remove();
  fetchResponse.mockReset();
  vi.useRealTimers();
  vi.unstubAllEnvs();
});

afterAll(() => vi.unstubAllGlobals());

async function mountImport() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/', component: UserImport }],
  });
  await router.push('/');
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = {
    id: 8,
    username: 'operator',
    nickname: '操作员',
    password_initialized: true,
    roles: [],
    perms: ['user:create'],
  };
  root = document.createElement('div');
  document.body.append(root);
  app = createApp({ render: () => h(UserImport) })
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, auth);
  app.mount(root);
  return { page: root, router };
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
}

function fill(selector: string, text: string) {
  const input = document.querySelector<HTMLInputElement>(selector);
  if (!input) throw new Error(`Missing input ${selector}`);
  input.value = text;
  input.dispatchEvent(new Event('input', { bubbles: true }));
  return input;
}

function workbook(filename = 'accounts.xlsx', username = '001234') {
  const book = utils.book_new();
  utils.book_append_sheet(
    book,
    utils.aoa_to_sheet([['旧模板'], [], [], [], [], ['', username, '甲', '课程']]),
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
    expect(new URL(request.url).pathname).toBe('/api/admin/users/import');
    const body: ImportRequest = await request.json();
    bodies.push(body);
    const status = statuses[bodies.length - 1];
    if (status !== 200) return Response.json({ code: 'VALIDATION_FAILED' }, { status });
    return Response.json({
      code: 'OK',
      data: {
        created_count: body.items.length,
        items: body.items.map(({ username, nickname }, index) => ({
          user: { id: index + 32, username, nickname, password_initialized: false },
        })),
      },
    });
  });
  return bodies;
}

const dialog = () => document.querySelector('[role="dialog"]');

function pendingRows(page: HTMLElement) {
  // Each pending row has a remove control and a file name in its first span.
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
    expect(dialog()).toBeTruthy();
    expect(
      Array.from(dialog()?.querySelectorAll('tbody tr') ?? [], (row) =>
        row.querySelectorAll('td')[1]?.textContent?.trim(),
      ),
    ).toEqual(usernames);
  });
}

it('places the workbook mode and expiry controls in the upload card with no per-row mode', async () => {
  const { page } = await mountImport();
  const select = page.querySelector<HTMLElement>('.p-fileupload #import-user-mode');
  if (!select) throw new Error('Missing workbook mode Select');
  expect(page.querySelector('.p-fileupload .p-datepicker #bulk-user-expiry')).toBeTruthy();
  expect(
    page.querySelector<HTMLButtonElement>('.p-fileupload button[aria-label="解析文件"]')?.disabled,
  ).toBe(true);
  select.click();
  await vi.waitFor(() => {
    expect(
      [...document.querySelectorAll('[role="option"]')].map((item) => item.textContent?.trim()),
    ).toEqual(['逐人随机密码', '固定初始密码', '自定义统一密码']);
  });
});

it('rejects an impossible typed date and retries the corrected, confirmed instant', async () => {
  vi.stubEnv('TZ', 'Asia/Shanghai');
  vi.setSystemTime(new Date(2092, 1, 29, 9));
  const bodies = captureSubmissions([400, 200]);
  const { page } = await mountImport();
  expect(page.querySelector<HTMLInputElement>('#bulk-user-expiry')?.value).toBe('2096/02/29');
  expect(page.textContent).not.toContain('Asia/Shanghai');

  await choose('固定初始密码');
  selectWorkbook(page);
  const parse = button('解析文件', page);
  await vi.waitFor(() => expect(parse.disabled).toBe(false));
  const input = fill('#bulk-user-expiry', '2100/02/29');
  input.dispatchEvent(new FocusEvent('blur'));
  await vi.waitFor(() => expect(parse.disabled).toBe(true));
  expect(input.value).toBe('2100/02/29');
  parse.click();
  expect(dialog()).toBeNull();
  expect(bodies).toHaveLength(0);

  fill('#bulk-user-expiry', '2096/02/29');
  await vi.waitFor(() => expect(parse.disabled).toBe(false));
  parse.click();
  await vi.waitFor(() =>
    expect(dialog()?.textContent).toContain('2096-02-29 00:00 Asia/Shanghai (UTC+08:00)'),
  );
  button('确认导入').click();
  await vi.waitFor(() => {
    expect(bodies).toHaveLength(1);
    expect(button('确认导入').disabled).toBe(false);
  });
  vi.setSystemTime(new Date(2093, 1, 12));
  button('确认导入').click();
  await vi.waitFor(() => expect(bodies).toHaveLength(2));
  expect(bodies[0]).toEqual({
    default_expire_at: '2096-02-28T16:00:00.000Z',
    initial_password_mode: 'OWNER_DEFAULT',
    need_change_password: true,
    items: [{ username: '001234', student_no: '001234', nickname: '课程甲' }],
  });
  expect(bodies[1]).toEqual(bodies[0]);
});

it('accepts explicit clearing for workbook import, with a masked custom value only for submission', async () => {
  const bodies = captureSubmissions([200]);
  const { page, router } = await mountImport();
  await choose('自定义统一密码');
  const password = '#import-uniform-password';
  await vi.waitFor(() =>
    expect(page.querySelector<HTMLInputElement>(password)?.type).toBe('password'),
  );
  fill(password, 'Workbook-Fixture8!');
  selectWorkbook(page);
  fill('#bulk-user-expiry', '');
  const parse = button('解析文件', page);
  await vi.waitFor(() => expect(parse.disabled).toBe(false));
  parse.click();
  await vi.waitFor(() => expect(dialog()?.textContent).toContain('长期有效'));
  expect(dialog()?.textContent).not.toContain('Workbook-Fixture8!');
  button('确认导入').click();
  await vi.waitFor(() => expect(bodies).toHaveLength(1));
  expect(bodies[0]).toMatchObject({
    initial_password_mode: 'CUSTOM_UNIFORM',
    initial_password: 'Workbook-Fixture8!',
  });
  expect(bodies[0]?.default_expire_at).toBeUndefined();
  await router.push('/?mode=generate');
  await vi.waitFor(() =>
    expect(page.querySelector('#generate-user-mode')?.textContent).toContain('随机生成'),
  );
  expect(page.querySelector(password)).toBeNull();
  expect(page.querySelector<HTMLTextAreaElement>('[aria-label="逐行密码"]')?.value).toBe('');
});

it.each([
  { index: 0, keptFile: 'B.xlsx', keptUser: '000202' },
  { index: 1, keptFile: 'A.xlsx', keptUser: '000101' },
])(
  'after switching modes, removes only the selected row and imports $keptFile',
  async ({ index, keptFile, keptUser }) => {
    const bodies = captureSubmissions([200]);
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
    button('确认导入').click();
    await vi.waitFor(() => expect(dialog()?.textContent).toContain('已创建 1 名用户。'));
    expect(bodies.map(({ items }) => items.map(({ username }) => username))).toEqual([[keptUser]]);
  },
);

it('retains the other workbook after removal and permits selecting the removed file again', async () => {
  const { page } = await mountImport();
  const a = workbook('A.xlsx', '000101');
  const b = workbook('B.xlsx', '000202');
  selectWorkbook(page, a, b);
  await expectPending(page, ['A.xlsx', 'B.xlsx']);
  removePending(page, 0);
  await expectPending(page, ['B.xlsx']);
  selectWorkbook(page, a);
  await expectPending(page, ['B.xlsx', 'A.xlsx']);
  await expectPreview(page, ['000202', '000101']);
});

it('keeps same-name files with different contents and ignores repeated selections of the same contents', async () => {
  const { page } = await mountImport();
  const a = workbook('Accounts.xlsx', '000101');
  const b = workbook('Accounts.xlsx', '000202');
  const repeatA = new File([a], a.name, { lastModified: a.lastModified });
  expect(a.size).toBe(b.size);
  selectWorkbook(page, a, b, repeatA);
  await expectPending(page, [a.name, b.name]);
  selectWorkbook(page, repeatA);
  await expectPreview(page, ['000101', '000202']);
});

it.each(['自定义统一密码', '固定初始密码'])(
  'removing a pending workbook preserves expiry and %s',
  async (label) => {
    const { page } = await mountImport();
    await choose(label);
    const expiry = fill('#bulk-user-expiry', '2096/02/29');
    if (label === '自定义统一密码') {
      await vi.waitFor(() => expect(page.querySelector('#import-uniform-password')).toBeTruthy());
      fill('#import-uniform-password', 'Workbook-Fixture8!');
    }
    selectWorkbook(page, workbook('A.xlsx', '000101'), workbook('B.xlsx', '000202'));
    await expectPending(page, ['A.xlsx', 'B.xlsx']);
    removePending(page, 0);
    await expectPending(page, ['B.xlsx']);
    expect(page.querySelector('#bulk-user-expiry')).toBe(expiry);
    expect(expiry.value).toBe('2096/02/29');
    expect(page.querySelector('#import-user-mode')?.textContent?.trim()).toBe(label);
    await expectPreview(page, ['000202']);
    expect(dialog()?.textContent).toContain('2096-02-29 00:00');
  },
);
