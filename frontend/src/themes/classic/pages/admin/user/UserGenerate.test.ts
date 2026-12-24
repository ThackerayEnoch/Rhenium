import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import type { UserImport as ImportRequest } from '@/features/admin/api';
import UserImport from './UserImport.vue';

const fetchResponse = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});
const actor = {
  id: 9,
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
});
afterAll(() => vi.unstubAllGlobals());

function ok(data: unknown) {
  return Response.json({ code: 'OK', data });
}

async function mountGenerator() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/import', component: UserImport }],
  });
  await router.push('/import?mode=generate');
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = actor;
  const page = document.createElement('div');
  root = page;
  document.body.append(page);
  app = createApp({ render: () => h(UserImport) })
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, auth);
  const notice = vi.spyOn(app.config.globalProperties.$toast, 'add');
  app.mount(page);
  return { page, router, auth, notice };
}

function button(label: string, container: ParentNode = document) {
  const control = container.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`);
  if (!control) throw new Error(`Missing button ${label}`);
  return control;
}

function fill(selector: string, text: string) {
  const input = document.querySelector<HTMLInputElement | HTMLTextAreaElement>(selector);
  if (!input) throw new Error(`Missing input ${selector}`);
  input.value = text;
  input.dispatchEvent(new Event('input', { bubbles: true }));
}

async function choose(label: string) {
  const select = document.querySelector<HTMLElement>('#generate-user-mode');
  if (select?.getAttribute('aria-expanded') !== 'true') select?.click();
  const option = await vi.waitFor(() => {
    const match = [...document.querySelectorAll<HTMLElement>('[role="option"]')].find(
      (item) => item.textContent?.trim() === label,
    );
    if (!match) throw new Error(`Missing mode: ${label}`);
    return match;
  });
  option.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
}

const dialog = () => document.querySelector('[role="dialog"]');
const passwordField = 'textarea[aria-label="逐行密码"]';

it('offers exactly three modes, keeps all three fields present and clears passwords on mode switch', async () => {
  const { page } = await mountGenerator();
  const password = () => page.querySelector<HTMLTextAreaElement>(passwordField);
  expect([...page.querySelectorAll('textarea')].map((field) => field.getAttribute('rows'))).toEqual(
    ['10', '10', '10'],
  );
  expect(password()?.disabled).toBe(true);
  expect(password()?.value).toBe('');
  page.querySelector<HTMLElement>('#generate-user-mode')?.click();
  await vi.waitFor(() => {
    expect(
      [...document.querySelectorAll('[role="option"]')].map((item) => item.textContent?.trim()),
    ).toEqual(['随机生成', '默认密码', '手动输入']);
  });
  expect(document.querySelector('input[type="password"]')).toBeNull();
  await choose('默认密码');
  await vi.waitFor(() => {
    const toggle = button('首次登录需要修改密码');
    expect(toggle.disabled).toBe(true);
    expect(toggle.getAttribute('aria-pressed')).toBe('true');
    expect(password()?.disabled).toBe(true);
    expect(password()?.value).toBe('');
    expect(password()?.placeholder).toContain('非本段提示文字');
    expect(page.querySelector('[role="note"]')?.textContent).toContain('并非实际密码');
  });
  await choose('手动输入');
  await vi.waitFor(() => expect(password()?.disabled).toBe(false));
  fill(passwordField, 'Fixture-Edit8!');
  await choose('随机生成');
  await vi.waitFor(() => expect(password()?.disabled).toBe(true));
  expect(password()?.value).toBe('');
  await choose('手动输入');
  await vi.waitFor(() => expect(password()?.disabled).toBe(false));
  expect(password()?.value).toBe('');
  expect(fetchResponse).not.toHaveBeenCalled();
});

it('rejects lonely and missing passwords with line-specific Toasts and zero requests', async () => {
  const { notice } = await mountGenerator();
  await choose('手动输入');
  await vi.waitFor(() => expect(document.querySelector(passwordField)).toBeTruthy());
  fill('#generate-usernames', 'first\n\nsecond');
  fill(passwordField, 'Fixture-A7!\nFixture-Orphan!\nFixture-B8!');
  button('保存用户').click();
  await vi.waitFor(() =>
    expect(notice).toHaveBeenLastCalledWith(
      expect.objectContaining({ summary: '第 2 行缺少用户名。' }),
    ),
  );
  fill(passwordField, 'Fixture-A7!');
  button('保存用户').click();
  await vi.waitFor(() =>
    expect(notice).toHaveBeenLastCalledWith(
      expect.objectContaining({ summary: '第 3 行缺少密码。' }),
    ),
  );
  expect(dialog()).toBeNull();
  expect(fetchResponse).not.toHaveBeenCalled();
});

it.each([200, 400, 503])(
  'binds passwords to immutable preview IDs and only enables delivery after a confirmed response (%s)',
  async (status) => {
    const bodies: ImportRequest[] = [];
    fetchResponse.mockImplementation(async (request) => {
      if (new URL(request.url).pathname !== '/api/admin/users/import')
        throw new Error('Unexpected path');
      const body: ImportRequest = await request.json();
      bodies.push(body);
      if (status !== 200) return Response.json({ code: 'VALIDATION_FAILED' }, { status });
      return ok({
        created_count: 1,
        items: [
          { user: { ...body.items[0], id: 32, nickname: '=1+1', password_initialized: true } },
        ],
      });
    });
    const { page, notice } = await mountGenerator();
    await choose('手动输入');
    await vi.waitFor(() => expect(document.querySelector(passwordField)).toBeTruthy());
    fill('#generate-usernames', 'first\n\nsecond\n');
    fill('#generate-nicknames', '第一行\n\n=1+1');
    fill(passwordField, 'Fixture-A7!\n\nFixture-B8!');
    expect(button('复制JSON', page).disabled).toBe(true);
    expect(button('导出数据', page).disabled).toBe(true);
    button('保存用户').click();
    await vi.waitFor(() => expect(dialog()?.textContent).toContain('second'));
    expect(dialog()?.textContent).not.toContain('Fixture-');
    expect(page.querySelector('pre')?.textContent).not.toContain('Fixture-');
    expect(document.querySelector<HTMLTextAreaElement>(passwordField)?.value).toBe('');
    const usernameCell = [...(dialog()?.querySelectorAll('td') ?? [])].find(
      (cell) => cell.textContent === 'first',
    );
    if (!usernameCell) throw new Error('Missing username cell');
    usernameCell.click();
    expect(usernameCell.querySelector('input')).toBeNull();
    button('移除预览行').click();
    await vi.waitFor(() => expect(dialog()?.textContent).not.toContain('first'));
    button('确认导入').click();
    await vi.waitFor(() => expect(notice).toHaveBeenCalled());
    expect(bodies).toHaveLength(1);
    expect(bodies[0]?.initial_password_mode).toBe('MANUAL_PER_ROW');
    expect(bodies[0]?.initial_password).toBeUndefined();
    expect(bodies[0]?.items).toEqual([
      { username: 'second', nickname: '=1+1', password: 'Fixture-B8!' },
    ]);
    expect(button('复制JSON', page).disabled).toBe(status !== 200);
    expect(button('导出数据', page).disabled).toBe(status !== 200);
    expect(page.querySelector('pre')?.textContent).not.toContain('Fixture-');
    if (status !== 200) {
      expect(button('确认导入').disabled).toBe(true);
      button('确认导入').click();
      expect(bodies).toHaveLength(1);
    } else {
      expect(document.querySelector('button[aria-label="下载随机初始值 Excel"]')).toBeNull();
    }
  },
);

it('drops prepared manual credentials on cancel, permission loss and changing the entry', async () => {
  const { page, router, auth } = await mountGenerator();
  await choose('手动输入');
  await vi.waitFor(() => expect(document.querySelector(passwordField)).toBeTruthy());
  fill('#generate-usernames', 'first');
  for (const reset of [
    () => button('取消').click(),
    () => {
      auth.state.user = { ...actor, perms: [] };
    },
    () => router.push('/import'),
  ]) {
    await vi.waitFor(() => expect(button('保存用户', page).disabled).toBe(false));
    fill(passwordField, 'Fixture-Transient7!');
    button('保存用户', page).click();
    await vi.waitFor(() => expect(dialog()?.textContent).toContain('first'));
    await reset();
    await vi.waitFor(() => expect(dialog()).toBeNull());
    expect(document.querySelector<HTMLTextAreaElement>(passwordField)?.value ?? '').toBe('');
    auth.state.user = actor;
  }
  expect(fetchResponse).not.toHaveBeenCalled();
});

it.each([
  ['随机生成', 'RANDOM_ALPHANUMERIC_10'],
  ['默认密码', 'OWNER_DEFAULT'],
] as const)(
  'requires preview confirmation and keeps ordinary delivery separate in %s mode',
  async (label, mode) => {
    let payload: ImportRequest | undefined;
    fetchResponse.mockImplementation(async (request) => {
      if (new URL(request.url).pathname !== '/api/admin/users/import')
        throw new Error('Unexpected path');
      const body: ImportRequest = await request.json();
      payload = body;
      return ok({
        created_count: 1,
        items: [
          {
            user: { id: 71, username: 'first', nickname: '确认账号', password_initialized: false },
          },
        ],
      });
    });
    const { page } = await mountGenerator();
    await choose(label);
    fill('#generate-usernames', 'first');
    await vi.waitFor(() => expect(button('保存用户', page).disabled).toBe(false));
    button('保存用户', page).click();
    await vi.waitFor(() => expect(dialog()?.textContent).toContain('first'));
    expect(payload).toBeUndefined();
    expect(button('复制JSON', page).disabled).toBe(true);
    button('确认导入').click();
    await vi.waitFor(() => expect(button('导出数据', page).disabled).toBe(false));
    expect(payload).toMatchObject({ initial_password_mode: mode, need_change_password: true });
    if (mode === 'RANDOM_ALPHANUMERIC_10') {
      expect(payload?.items[0]?.password).toMatch(/^[A-HJ-NP-Za-km-np-z2-9]{10}$/);
      expect(payload?.initial_password).toBeUndefined();
      const download = button('下载随机初始值 Excel');
      download.click();
      await vi.waitFor(() =>
        expect(dialog()?.textContent).toContain('下载文件含可读取的随机初始值'),
      );
      expect(fetchResponse).toHaveBeenCalledTimes(1);
      button('取消下载').click();
    } else {
      expect(payload?.items[0]?.password).toBeUndefined();
      expect(payload?.initial_password).toBeUndefined();
      expect(document.querySelector('[aria-label="下载随机初始值 Excel"]')).toBeNull();
    }
  },
);

it('blocks an invalid or cleared picker input and uses only the corrected expiry', async () => {
  vi.setSystemTime(new Date(2096, 1, 28, 12, 34, 56));
  const { page } = await mountGenerator();
  const expiry = page.querySelector<HTMLInputElement>('#bulk-user-expiry');
  expect(expiry?.value).toBe('2096/02/29 12:34');
  fill('#generate-usernames', 'first');
  const save = button('保存用户', page);
  for (const invalid of ['2100/02/29 12:34', '2096/02/29', '']) {
    fill('#bulk-user-expiry', invalid);
    expiry?.dispatchEvent(new FocusEvent('blur'));
    await vi.waitFor(() => expect(save.disabled).toBe(true));
    expect(expiry?.value).toBe(invalid);
    save.click();
    expect(dialog()).toBeNull();
  }
  expect(fetchResponse).not.toHaveBeenCalled();
  fill('#bulk-user-expiry', '2096/02/29 15:43');
  await vi.waitFor(() => expect(save.disabled).toBe(false));
  save.click();
  await vi.waitFor(() => expect(dialog()?.textContent).toContain('2096-02-29 15:43'));
});

it('explains an adjusted default, rejects the typed spring gap and confirms the earlier fall instant', async () => {
  vi.stubEnv('TZ', 'America/New_York');
  vi.setSystemTime(new Date(2026, 2, 7, 2, 30, 43));
  const { page } = await mountGenerator();
  expect(page.querySelector<HTMLInputElement>('#bulk-user-expiry')?.value).toBe('2026/03/08 03:00');
  expect(page.textContent).toContain('已顺延至首个有效分钟');
  fill('#generate-usernames', 'first');
  fill('#bulk-user-expiry', '2026/03/08 02:30');
  const save = button('保存用户', page);
  await vi.waitFor(() => expect(save.disabled).toBe(true));
  expect(page.textContent).not.toContain('已顺延至首个有效分钟');
  fill('#bulk-user-expiry', '2026/11/01 01:30');
  await vi.waitFor(() => expect(save.disabled).toBe(false));
  save.click();
  await vi.waitFor(() => {
    expect(dialog()?.textContent).toContain('2026-11-01 01:30 America/New_York (UTC-04:00)');
  });

  let value: ImportRequest | undefined;
  fetchResponse.mockImplementation(async (request) => {
    value = await request.json();
    return ok({
      created_count: 1,
      items: [
        {
          user: {
            id: 81,
            username: 'first',
            nickname: '确认账号',
            password_initialized: false,
          },
        },
      ],
    });
  });
  button('确认导入').click();
  await vi.waitFor(() => expect(value?.default_expire_at).toBe('2026-11-01T05:30:00.000Z'));
});
