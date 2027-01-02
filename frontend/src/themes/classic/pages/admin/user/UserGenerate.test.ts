import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, nextTick, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import { randomResultLifetime } from '@/features/admin/bulkUserResult';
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
  vi.restoreAllMocks();
});
afterAll(() => vi.unstubAllGlobals());

function ok(data: unknown, status = 200) {
  return Response.json({ code: 'OK', data }, { status });
}

function created(data: unknown) {
  return ok(data, 201);
}

function emptyPreflight() {
  return ok({ existing_usernames: [], existing_emails: [], existing_student_nos: [] });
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

async function chooseMode(label: '随机生成' | '默认密码' | '手动输入') {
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
  await nextTick();
}

function tableRowPasswords(page: HTMLElement): Record<string, string> {
  const map: Record<string, string> = {};
  for (const row of page.querySelectorAll('tbody tr')) {
    const cells = row.querySelectorAll('td');
    const username = cells[1]?.textContent?.trim();
    const pwd = row.querySelector('code')?.textContent?.trim();
    if (username && pwd) map[username] = pwd;
  }
  return map;
}

async function goToPreviewPage6(page: HTMLElement) {
  const previewTable = page.querySelector('.p-datatable');
  if (!previewTable) throw new Error('Missing preview DataTable');
  const nextBtn = previewTable.querySelector<HTMLButtonElement>('button[aria-label="Next Page"]');
  if (!nextBtn) throw new Error('Missing Next Page button');
  for (let step = 0; step < 5; step += 1) {
    nextBtn.click();
    await nextTick();
  }
}

const dialog = () => document.querySelector('[role="dialog"]');
const passwordField = 'textarea[aria-label="逐行密码"]';

it('opens directly into paste-lines entry with no rule generator or raw JSON pre, co-locates policy controls, offers strictly three modes, and clears manual password on switch', async () => {
  const { page } = await mountGenerator();
  expect(page.querySelector('pre')).toBeNull();
  expect(page.querySelector('#rule-prefix')).toBeNull();
  expect(page.textContent).not.toContain('按规则批量生成');
  expect(page.querySelector('button[aria-label="生成账号列表"]')).toBeNull();
  expect(page.querySelector('#generate-usernames')).toBeTruthy();
  expect(page.querySelector('#generate-nicknames')).toBeTruthy();
  expect(page.querySelector(passwordField)).toBeNull();

  const policySection = page.querySelector<HTMLElement>('section[aria-label="账号策略设置"]');
  expect(policySection).toBeTruthy();
  expect(policySection?.querySelector('#generate-user-mode')).toBeTruthy();
  expect(policySection?.querySelector('.p-datepicker #bulk-user-expiry')).toBeTruthy();
  expect(page.querySelector('h1')?.parentElement?.querySelector('#generate-user-mode')).toBeNull();

  const initialToggle = button('首次登录需要修改密码');
  expect(initialToggle.disabled).toBe(false);
  expect(initialToggle.getAttribute('aria-pressed')).toBe('false');
  expect(page.textContent).toContain('首次改密：无需');

  page.querySelector<HTMLElement>('#generate-user-mode')?.click();
  await vi.waitFor(() => {
    expect(
      [...document.querySelectorAll('[role="option"]')].map((item) => item.textContent?.trim()),
    ).toEqual(['随机生成', '默认密码', '手动输入']);
  });
  expect(document.querySelector('input[type="password"]')).toBeNull();

  await chooseMode('默认密码');
  await vi.waitFor(() => {
    const toggle = button('首次登录需要修改密码');
    expect(toggle.disabled).toBe(true);
    expect(toggle.getAttribute('aria-pressed')).toBe('true');
    expect(page.textContent).toContain('首次改密：需要');
    expect(page.querySelector('[role="note"]')?.textContent).toContain('并非实际密码');
    expect(page.querySelector(passwordField)).toBeNull();
  });

  await chooseMode('手动输入');
  await vi.waitFor(() => {
    expect(page.querySelector<HTMLTextAreaElement>(passwordField)).toBeTruthy();
    const toggle = button('首次登录需要修改密码');
    expect(toggle.disabled).toBe(false);
    expect(toggle.getAttribute('aria-pressed')).toBe('false');
    expect(page.textContent).toContain('首次改密：无需');
  });
  fill(passwordField, 'Fixture-Edit8!');

  await chooseMode('随机生成');
  await vi.waitFor(() => {
    expect(page.querySelector(passwordField)).toBeNull();
    const toggle = button('首次登录需要修改密码');
    expect(toggle.disabled).toBe(false);
    expect(toggle.getAttribute('aria-pressed')).toBe('false');
  });

  await chooseMode('手动输入');
  await vi.waitFor(() =>
    expect(page.querySelector<HTMLTextAreaElement>(passwordField)?.value).toBe(''),
  );
  expect(fetchResponse).not.toHaveBeenCalled();
});

it('rejects lonely and missing manual passwords with line-specific Toasts and zero requests', async () => {
  const { notice } = await mountGenerator();
  await chooseMode('手动输入');
  await vi.waitFor(() => expect(document.querySelector(passwordField)).toBeTruthy());
  fill('#generate-usernames', 'first\n\nsecond');
  fill(passwordField, 'Fixture-A7!\nFixture-Orphan!\nFixture-B8!');
  button('载入预览列表').click();
  await vi.waitFor(() =>
    expect(notice).toHaveBeenLastCalledWith(
      expect.objectContaining({ summary: '第 2 行缺少用户名。' }),
    ),
  );
  fill(passwordField, 'Fixture-A7!');
  button('载入预览列表').click();
  await vi.waitFor(() =>
    expect(notice).toHaveBeenLastCalledWith(
      expect.objectContaining({ summary: '第 3 行缺少密码。' }),
    ),
  );
  expect(fetchResponse).not.toHaveBeenCalled();
});

it.each([201, 400, 503])(
  'isolates manual passwords, locks username editing, and enables confirmed metadata only after 201 (%s)',
  async (status) => {
    const bodies: ImportRequest[] = [];
    fetchResponse.mockImplementation(async (request) => {
      const path = new URL(request.url).pathname;
      if (path === '/api/admin/users/import/check') return emptyPreflight();
      if (path !== '/api/admin/users/import') throw new Error(`Unexpected path ${path}`);
      const body: ImportRequest = await request.json();
      bodies.push(body);
      if (status !== 201) return Response.json({ code: 'VALIDATION_FAILED' }, { status });
      return created({
        created_count: 1,
        items: [
          { user: { ...body.items[0], id: 32, nickname: '=1+1', password_initialized: true } },
        ],
      });
    });

    const { page, notice } = await mountGenerator();
    await chooseMode('手动输入');
    await vi.waitFor(() => expect(document.querySelector(passwordField)).toBeTruthy());
    fill('#generate-usernames', 'first\n\nsecond\n');
    fill('#generate-nicknames', '第一行\n\n=1+1');
    fill(passwordField, 'Fixture-A7!\n\nFixture-B8!');
    button('载入预览列表').click();

    await vi.waitFor(() => expect(page.textContent).toContain('second'));
    expect(page.textContent).not.toContain('Fixture-');
    expect(document.querySelector<HTMLTextAreaElement>(passwordField)?.value).toBe('');
    expect(page.querySelector('button[aria-label="导出待导入草稿 Excel"]')).toBeNull();

    const usernameCell = [...page.querySelectorAll('tbody td')].find(
      (cell) => cell.textContent?.trim() === 'first',
    );
    if (!usernameCell) throw new Error('Missing username cell');
    usernameCell.click();
    expect(usernameCell.querySelector('input')).toBeNull();

    button('移除预览行', page).click();
    await vi.waitFor(() => expect(page.textContent).not.toContain('first'));

    button('确认导入', page).click();
    await vi.waitFor(() => expect(notice).toHaveBeenCalled());
    expect(bodies).toHaveLength(1);
    expect(bodies[0]?.initial_password_mode).toBe('MANUAL_PER_ROW');
    expect(bodies[0]?.initial_password).toBeUndefined();
    expect(bodies[0]?.need_change_password).toBe(false);
    expect(bodies[0]?.items).toEqual([
      { username: 'second', nickname: '=1+1', password: 'Fixture-B8!' },
    ]);

    if (status === 201) {
      expect(button('复制JSON', page).disabled).toBe(false);
      expect(button('导出数据', page).disabled).toBe(false);
      expect(document.querySelector('button[aria-label="下载随机初始值 Excel"]')).toBeNull();
    } else {
      expect(page.querySelector('button[aria-label="复制JSON"]')).toBeNull();
    }
  },
);

it('binds random passwords by stable normalized username across insert-top, delete-top, swap, and duplicate resolution', async () => {
  const submitted: ImportRequest[] = [];
  fetchResponse.mockImplementation(async (request) => {
    const path = new URL(request.url).pathname;
    if (path === '/api/admin/users/import/check') return emptyPreflight();
    if (path === '/api/admin/users/import') {
      const body: ImportRequest = await request.json();
      submitted.push(body);
      return created({
        created_count: body.items.length,
        items: body.items.map((item, idx) => ({
          user: {
            id: idx + 200,
            username: item.username,
            nickname: item.nickname ?? item.username,
            password_initialized: false,
          },
        })),
      });
    }
    throw new Error(`Unexpected path ${path}`);
  });

  const { page } = await mountGenerator();
  fill('#generate-usernames', 'alice_01\nbobby_02');
  await vi.waitFor(() =>
    expect(Object.keys(tableRowPasswords(page))).toEqual(['alice_01', 'bobby_02']),
  );
  const initial = tableRowPasswords(page);
  expect(initial.alice_01).not.toBe(initial.bobby_02);

  // 1) Insert at top: alice_01 & bobby_02 keep exact passwords; top_new gets fresh non-inherited password
  fill('#generate-usernames', 'top_new\nalice_01\nbobby_02');
  await vi.waitFor(() =>
    expect(Object.keys(tableRowPasswords(page))).toEqual(['top_new', 'alice_01', 'bobby_02']),
  );
  const afterInsert = tableRowPasswords(page);
  expect(afterInsert.alice_01).toBe(initial.alice_01);
  expect(afterInsert.bobby_02).toBe(initial.bobby_02);
  expect(afterInsert.top_new).not.toBe(initial.alice_01);
  expect(afterInsert.top_new).not.toBe(initial.bobby_02);

  // 2) Delete top lines (top_new + alice_01): bobby_02 MUST keep bobby_02's password, NEVER inherit alice_01's
  fill('#generate-usernames', 'bobby_02');
  await vi.waitFor(() => expect(Object.keys(tableRowPasswords(page))).toEqual(['bobby_02']));
  expect(tableRowPasswords(page).bobby_02).toBe(initial.bobby_02);
  expect(tableRowPasswords(page).bobby_02).not.toBe(initial.alice_01);

  // 3) Re-add alice_01 (new instance) and swap order: both keep their own passwords across swap
  fill('#generate-usernames', 'alice_01\nbobby_02');
  await vi.waitFor(() =>
    expect(Object.keys(tableRowPasswords(page))).toEqual(['alice_01', 'bobby_02']),
  );
  const beforeSwap = tableRowPasswords(page);
  expect(beforeSwap.bobby_02).toBe(initial.bobby_02);
  fill('#generate-usernames', 'bobby_02\nalice_01');
  await vi.waitFor(() =>
    expect(Object.keys(tableRowPasswords(page))).toEqual(['bobby_02', 'alice_01']),
  );
  const afterSwap = tableRowPasswords(page);
  expect(afterSwap.bobby_02).toBe(beforeSwap.bobby_02);
  expect(afterSwap.alice_01).toBe(beforeSwap.alice_01);

  // 4) Introduce duplicate alice_01, then resolve duplicate -> bobby_02 stays intact, new charlie_03 never inherits alice_01
  fill('#generate-usernames', 'bobby_02\nalice_01\nALICE_01');
  await vi.waitFor(() => expect(page.textContent).toContain('批内重复 2 行'));
  expect(tableRowPasswords(page).bobby_02).toBe(beforeSwap.bobby_02);

  fill('#generate-usernames', 'bobby_02\nalice_01\ncharlie_03');
  await vi.waitFor(() =>
    expect(Object.keys(tableRowPasswords(page))).toEqual(['bobby_02', 'alice_01', 'charlie_03']),
  );
  const finalMap = tableRowPasswords(page);
  expect(finalMap.bobby_02).toBe(beforeSwap.bobby_02);
  expect(finalMap.charlie_03).not.toBe(beforeSwap.alice_01);
  expect(finalMap.charlie_03).not.toBe(finalMap.alice_01);

  // Submit and verify per-user password parity and default need_change_password = false
  button('确认导入', page).click();
  await vi.waitFor(() => expect(submitted).toHaveLength(1));
  expect(submitted[0]?.need_change_password).toBe(false);
  expect(submitted[0]?.items.map((item) => [item.username, item.password])).toEqual([
    ['bobby_02', finalMap.bobby_02],
    ['alice_01', finalMap.alice_01],
    ['charlie_03', finalMap.charlie_03],
  ]);
});

it('generates visible random passwords, preserves passwords on nickname edit, tracks stale draft export, and submits exact bound passwords', async () => {
  const createObjectURL = vi.fn(() => 'blob:draft');
  const revokeObjectURL = vi.fn();
  vi.stubGlobal('URL', Object.assign(URL, { createObjectURL, revokeObjectURL }));
  const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});

  const submitted: ImportRequest[] = [];
  fetchResponse.mockImplementation(async (request) => {
    const path = new URL(request.url).pathname;
    if (path === '/api/users/me') {
      expect(request.cache).toBe('no-store');
      return ok(actor);
    }
    if (path === '/api/admin/users/import/check') {
      const body = await request.json();
      expect(body.items.every((item: Record<string, unknown>) => !('password' in item))).toBe(true);
      return emptyPreflight();
    }
    if (path === '/api/admin/users/import') {
      const body: ImportRequest = await request.json();
      submitted.push(body);
      return created({
        created_count: body.items.length,
        items: body.items.map((item, idx) => ({
          user: {
            id: idx + 100,
            username: item.username,
            nickname: item.nickname ?? item.username,
            password_initialized: false,
          },
        })),
      });
    }
    throw new Error(`Unexpected path ${path}`);
  });

  const { page } = await mountGenerator();
  fill('#generate-usernames', 'alice_01\nbravo_02');
  fill('#generate-nicknames', '甲\n乙');

  await vi.waitFor(() => expect(page.querySelectorAll('tbody code')).toHaveLength(2));
  const initialPasswords = [...page.querySelectorAll('tbody code')].map((el) =>
    el.textContent?.trim(),
  );
  expect(initialPasswords[0]).toMatch(/^[A-HJ-NP-Za-km-np-z2-9]{10}$/);
  expect(initialPasswords[1]).toMatch(/^[A-HJ-NP-Za-km-np-z2-9]{10}$/);

  // Editing nickname preserves bound random passwords
  fill('#generate-nicknames', '甲改名\n乙');
  await nextTick();
  const afterNickPasswords = [...page.querySelectorAll('tbody code')].map((el) =>
    el.textContent?.trim(),
  );
  expect(afterNickPasswords).toEqual(initialPasswords);

  // Toggle password visibility mask
  button('隐藏密码', page).click();
  await nextTick();
  expect([...page.querySelectorAll('tbody code')].map((el) => el.textContent?.trim())).toEqual([
    '••••••••••',
    '••••••••••',
  ]);
  button('显示密码', page).click();
  await nextTick();
  expect([...page.querySelectorAll('tbody code')].map((el) => el.textContent?.trim())).toEqual(
    initialPasswords,
  );

  // Draft pre-import Excel export requires concise uncreated confirmation + live /api/users/me
  button('导出待导入草稿 Excel', page).click();
  await vi.waitFor(() => {
    expect(dialog()?.textContent).toContain('尚未导入系统');
    expect(dialog()?.textContent).toContain('含明文密码并保存在本地');
  });
  button('确认导出').click();
  await vi.waitFor(() => expect(clickSpy).toHaveBeenCalledTimes(1));
  expect(page.textContent).toContain('已导出当前草稿（未创建）');

  // Changing first-change flag from default false -> true marks prior draft export stale
  button('首次登录需要修改密码', page).click();
  await vi.waitFor(() => expect(page.textContent).toContain('上次导出的草稿 Excel 已过期'));

  // Regenerating single row password updates only that row
  const refreshBtns = page.querySelectorAll<HTMLButtonElement>(
    'button[aria-label="刷新该行随机密码"]',
  );
  refreshBtns[0]?.click();
  await nextTick();
  const updatedPasswords = [...page.querySelectorAll('tbody code')].map((el) =>
    el.textContent?.trim(),
  );
  expect(updatedPasswords[1]).toBe(initialPasswords[1]);

  // Submitting sends the EXACT bound passwords without re-rolling and toggled need_change_password = true
  button('确认导入', page).click();
  await vi.waitFor(() => expect(submitted).toHaveLength(1));
  expect(submitted[0]?.initial_password_mode).toBe('RANDOM_ALPHANUMERIC_10');
  expect(submitted[0]?.need_change_password).toBe(true);
  expect(submitted[0]?.items.map((item) => item.password)).toEqual(updatedPasswords);

  // Confirmed random Excel export is single-use and clears immediately on download
  await vi.waitFor(() => expect(button('下载随机初始值 Excel', page)).toBeTruthy());
  button('下载随机初始值 Excel', page).click();
  await vi.waitFor(() => {
    expect(dialog()?.textContent).toContain('仅含已创建账号的明文密码');
    expect(dialog()?.textContent).toContain('下载后将立即清除页面记录');
  });
  button('确认下载').click();
  await vi.waitFor(() => expect(clickSpy).toHaveBeenCalledTimes(2));
  await vi.waitFor(() =>
    expect(page.querySelector('button[aria-label="下载随机初始值 Excel"]')).toBeNull(),
  );
});

it('blocks draft export if permission is revoked or pagehide fires during async /api/users/me check', async () => {
  const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
  let resolveMe!: (res: Response) => void;
  fetchResponse.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        resolveMe = resolve;
      }),
  );

  const { page, auth } = await mountGenerator();
  fill('#generate-usernames', 'revoke_01\nrevoke_02');
  await vi.waitFor(() => expect(page.querySelectorAll('tbody code').length).toBeGreaterThan(0));

  button('导出待导入草稿 Excel', page).click();
  await vi.waitFor(() => expect(dialog()).toBeTruthy());
  button('确认导出').click();
  await vi.waitFor(() => expect(fetchResponse).toHaveBeenCalledTimes(1));

  auth.state.user = { ...actor, perms: [] };
  resolveMe(ok(actor));
  await nextTick();
  await Promise.resolve();

  expect(clickSpy).not.toHaveBeenCalled();
  expect(page.querySelectorAll('tbody code')).toHaveLength(0);
});

it('invalidates old preview on parse errors, blocks draft export/submit on duplicates, invalid date, or known DB conflicts, and resets preflight on identifier edit', async () => {
  const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
  const { page } = await mountGenerator();

  // Start with valid list
  fill('#generate-usernames', 'valid_01\nvalid_02');
  await vi.waitFor(() => expect(page.textContent).toContain('共 2 个'));
  expect(button('导出待导入草稿 Excel', page).disabled).toBe(false);

  // Transition valid -> >2000 rows: immediately clears old preview & blocks actions
  const over2000 = Array.from({ length: 2001 }, (_, i) => `over_${String(i + 1).padStart(4, '0')}`);
  fill('#generate-usernames', over2000.join('\n'));
  await vi.waitFor(() => expect(page.textContent).toContain('超过每批 2000'));
  expect(page.querySelectorAll('tbody tr')).toHaveLength(0);
  expect(button('导出待导入草稿 Excel', page).disabled).toBe(true);
  expect(button('确认导入', page).disabled).toBe(true);

  // Transition -> orphan nickname: still cleared & blocked
  fill('#generate-usernames', 'valid_01');
  fill('#generate-nicknames', '甲\n孤立昵称');
  await vi.waitFor(() => expect(page.textContent).toContain('第 2 行缺少用户名'));
  expect(page.querySelectorAll('tbody tr')).toHaveLength(0);
  expect(button('确认导入', page).disabled).toBe(true);

  // Fix nickname, introduce internal duplicate -> blocks draft export & submit
  fill('#generate-nicknames', '');
  fill('#generate-usernames', 'dup_name\nDUP_NAME');
  await vi.waitFor(() => expect(page.textContent).toContain('批内重复 2 行'));
  expect(button('导出待导入草稿 Excel', page).disabled).toBe(true);
  expect(button('确认导入', page).disabled).toBe(true);

  // Fix duplicate, then set invalid date -> blocks draft export, preflight & submit
  fill('#generate-usernames', 'valid_01\nvalid_02');
  await vi.waitFor(() => expect(button('导出待导入草稿 Excel', page).disabled).toBe(false));
  fill('#bulk-user-expiry', '2100/02/29 12:34');
  await vi.waitFor(() => expect(button('导出待导入草稿 Excel', page).disabled).toBe(true));
  expect(button('检测冲突', page).disabled).toBe(true);
  expect(button('确认导入', page).disabled).toBe(true);
  fill('#bulk-user-expiry', '2096/02/29 12:34');
  await vi.waitFor(() => expect(button('检测冲突', page).disabled).toBe(false));

  // Known DB conflict blocks draft export & submit until removed
  fetchResponse.mockResolvedValueOnce(
    ok({ existing_usernames: ['valid_01'], existing_emails: [], existing_student_nos: [] }),
  );
  button('检测冲突', page).click();
  await vi.waitFor(() => expect(page.textContent).toContain('库内冲突 1 行'));
  expect(button('导出待导入草稿 Excel', page).disabled).toBe(true);
  expect(button('确认导入', page).disabled).toBe(true);

  button('一键移除冲突行', page).click();
  await vi.waitFor(() => expect(page.textContent).toContain('共 1 个'));
  expect(button('导出待导入草稿 Excel', page).disabled).toBe(false);

  // Preflight passes with 0 conflicts -> editing username in table MUST reset preflight badge unconditionally
  fetchResponse.mockResolvedValueOnce(emptyPreflight());
  button('检测冲突', page).click();
  await vi.waitFor(() => expect(page.textContent).toContain('冲突预检通过'));

  const userCell = [...page.querySelectorAll('tbody td')].find(
    (cell) => cell.textContent?.trim() === 'valid_02',
  );
  if (!userCell) throw new Error('Missing username cell');
  userCell.click();
  await nextTick();
  const input = userCell.querySelector<HTMLInputElement>('input');
  if (!input) throw new Error('Missing username editor');
  input.value = 'valid_03';
  input.dispatchEvent(new Event('input', { bubbles: true }));
  input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', bubbles: true }));
  await vi.waitFor(() => expect(page.textContent).not.toContain('冲突预检通过'));
  expect(clickSpy).not.toHaveBeenCalled();
});

it('tracks stale draft export on inline table cell edit and blocks download if draft mutates mid-flight', async () => {
  const createObjectURL = vi.fn(() => 'blob:inline-edit');
  const revokeObjectURL = vi.fn();
  vi.stubGlobal('URL', Object.assign(URL, { createObjectURL, revokeObjectURL }));
  const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});

  fetchResponse.mockResolvedValueOnce(ok(actor));

  const { page } = await mountGenerator();
  fill('#generate-usernames', 'inline_01');
  fill('#generate-nicknames', '原昵称');
  await vi.waitFor(() => expect(page.querySelectorAll('tbody code')).toHaveLength(1));
  const originalPwd = page.querySelector('tbody code')?.textContent?.trim();

  button('导出待导入草稿 Excel', page).click();
  await vi.waitFor(() => expect(dialog()).toBeTruthy());
  button('确认导出').click();
  await vi.waitFor(() => expect(clickSpy).toHaveBeenCalledTimes(1));
  expect(page.textContent).not.toContain('上次导出的草稿 Excel 已过期');

  const nickCell = [...page.querySelectorAll('tbody td')].find(
    (cell) => cell.textContent?.trim() === '原昵称',
  );
  if (!nickCell) throw new Error('Missing nickname cell');
  nickCell.click();
  await nextTick();
  const cellInput = nickCell.querySelector<HTMLInputElement>('input');
  if (!cellInput) throw new Error('Missing cell editor input');
  cellInput.value = '表内新昵称';
  cellInput.dispatchEvent(new Event('input', { bubbles: true }));
  cellInput.dispatchEvent(
    new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', bubbles: true }),
  );
  await vi.waitFor(() => expect(page.textContent).toContain('上次导出的草稿 Excel 已过期'));
  expect(page.textContent).toContain('表内新昵称');
  expect(page.querySelector('tbody code')?.textContent?.trim()).toBe(originalPwd);

  let resolveSecondMe!: (res: Response) => void;
  fetchResponse.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        resolveSecondMe = resolve;
      }),
  );
  button('重新导出草稿', page).click();
  await vi.waitFor(() => expect(dialog()).toBeTruthy());
  button('确认导出').click();
  await vi.waitFor(() => expect(fetchResponse).toHaveBeenCalledTimes(2));

  button('全部刷新密码', page).click();
  resolveSecondMe(ok(actor));
  await nextTick();
  await Promise.resolve();
  expect(clickSpy).toHaveBeenCalledTimes(1);
});

it('runs 250-row (100/100/50) chunked import, halts on chunk-2 409, syncs TTL/download cleanup across preview & result, and requires explicit regeneration after expiry', async () => {
  vi.useFakeTimers();
  const createObjectURL = vi.fn(() => 'blob:partial-confirmed');
  const revokeObjectURL = vi.fn();
  vi.stubGlobal('URL', Object.assign(URL, { createObjectURL, revokeObjectURL }));
  const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});

  const importCalls: ImportRequest[] = [];
  let preflightCalls = 0;
  let failSecondChunk = true;

  fetchResponse.mockImplementation(async (request) => {
    const path = new URL(request.url).pathname;
    if (path === '/api/users/me') return ok(actor);
    if (path === '/api/admin/users/import/check') {
      preflightCalls += 1;
      return emptyPreflight();
    }
    if (path === '/api/admin/users/import') {
      const body: ImportRequest = await request.json();
      importCalls.push(body);
      if (failSecondChunk && importCalls.length === 2) {
        return Response.json(
          { code: 'USER_ALREADY_EXISTS', message: '用户名已存在' },
          { status: 409 },
        );
      }
      return created({
        created_count: body.items.length,
        items: body.items.map((item, index) => ({
          user: {
            id: importCalls.length * 1000 + index + 1,
            username: item.username,
            nickname: item.nickname ?? item.username,
            password_initialized: false,
          },
        })),
      });
    }
    throw new Error(`Unexpected path ${path}`);
  });

  const { page } = await mountGenerator();
  const names = Array.from({ length: 250 }, (_, i) => `stu250_${String(i + 1).padStart(3, '0')}`);
  fill('#generate-usernames', names.join('\n'));
  await vi.waitFor(() => expect(page.textContent).toContain('共 250 个'));
  expect(page.textContent).not.toContain('按每片');
  expect(page.textContent).not.toContain('跨分片无法整批回滚');

  button('确认导入', page).click();
  await vi.waitFor(() => expect(page.textContent).toContain('仅重试失败与未提交行（150 人）'));

  expect(preflightCalls).toBe(1);
  expect(importCalls.map((c) => c.items.length)).toEqual([100, 100]);
  expect(page.textContent).toContain('已创建 100');
  expect(page.textContent).toContain('失败 100');
  expect(page.textContent).toContain('未提交 50');

  // Advance 5-minute TTL -> clears BOTH confirmed result random AND halted preview rowPasswords!
  vi.advanceTimersByTime(randomResultLifetime);
  await nextTick();
  expect(page.querySelector('button[aria-label="下载随机初始值 Excel"]')).toBeNull();
  expect(page.querySelectorAll('tbody code')).toHaveLength(0);
  expect(button('仅重试失败与未提交行（150 人）', page).disabled).toBe(true);

  // Explicit regeneration prepares ONLY the 150 retryable rows (never silently re-rolling)
  button('为待重试行重新生成随机密码', page).click();
  await nextTick();
  expect(button('仅重试失败与未提交行（150 人）', page).disabled).toBe(false);

  failSecondChunk = false;
  button('仅重试失败与未提交行（150 人）', page).click();
  await vi.waitFor(() => expect(importCalls).toHaveLength(4));
  expect(preflightCalls).toBe(2);
  expect(importCalls.slice(2).map((c) => c.items.length)).toEqual([100, 50]);
  expect(importCalls[2]?.items[0]?.username).toBe('stu250_101');
  expect(importCalls[3]?.items[49]?.username).toBe('stu250_250');
  expect(clickSpy).not.toHaveBeenCalled();
});

it.each([200, 202, 503, 'mismatch'] as const)(
  'treats chunk-2 %s as unknown, immediately wipes unknown passwords, halts chunk 3, and allows confirmed export for chunk 1 only',
  async (scenario) => {
    const createObjectURL = vi.fn(() => 'blob:chunk1-only');
    const revokeObjectURL = vi.fn();
    vi.stubGlobal('URL', Object.assign(URL, { createObjectURL, revokeObjectURL }));
    const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});

    const importCalls: ImportRequest[] = [];
    let preflightCalls = 0;

    fetchResponse.mockImplementation(async (request) => {
      const path = new URL(request.url).pathname;
      if (path === '/api/users/me') return ok(actor);
      if (path === '/api/admin/users/import/check') {
        preflightCalls += 1;
        return emptyPreflight();
      }
      if (path === '/api/admin/users/import') {
        const body: ImportRequest = await request.json();
        importCalls.push(body);
        if (importCalls.length === 2) {
          if (scenario === 503) {
            return Response.json({ code: 'INTERNAL_ERROR' }, { status: 503 });
          }
          if (scenario === 200 || scenario === 202) {
            // Exact matching body but NON-201 HTTP status -> MUST be treated as unverifiable unknown!
            return ok(
              {
                created_count: body.items.length,
                items: body.items.map((item, idx) => ({
                  user: {
                    id: 6000 + idx,
                    username: item.username,
                    nickname: item.username,
                    password_initialized: false,
                  },
                })),
              },
              scenario,
            );
          }
          // Mismatched 201 response (wrong username)
          return created({
            created_count: body.items.length,
            items: body.items.map((item, idx) => ({
              user: {
                id: 5000 + idx,
                username: idx === 0 ? 'wrong_user' : item.username,
                nickname: item.username,
                password_initialized: false,
              },
            })),
          });
        }
        return created({
          created_count: body.items.length,
          items: body.items.map((item, idx) => ({
            user: {
              id: importCalls.length * 1000 + idx + 1,
              username: item.username,
              nickname: item.username,
              password_initialized: false,
            },
          })),
        });
      }
      throw new Error(`Unexpected path ${path}`);
    });

    const { page } = await mountGenerator();
    const names = Array.from({ length: 250 }, (_, i) => `unk250_${String(i + 1).padStart(3, '0')}`);
    fill('#generate-usernames', names.join('\n'));
    await vi.waitFor(() => expect(page.textContent).toContain('共 250 个'));

    button('确认导入', page).click();
    await vi.waitFor(() => expect(page.textContent).toContain('仅重试失败与未提交行（50 人）'));

    expect(importCalls.map((c) => c.items.length)).toEqual([100, 100]);
    expect(page.textContent).toContain('已创建 100');
    expect(page.textContent).toContain('结果未知 100');
    expect(page.textContent).toContain('未提交 50');

    // Confirmed export is available for chunk 1 ONLY, and downloading clears BOTH confirmed AND remaining preview passwords
    button('下载随机初始值 Excel', page).click();
    await vi.waitFor(() => expect(button('确认下载')).toBeTruthy());
    button('确认下载').click();
    await vi.waitFor(() => expect(clickSpy).toHaveBeenCalledTimes(1));
    await vi.waitFor(() => expect(page.querySelectorAll('tbody code')).toHaveLength(0));

    // Must explicitly regenerate passwords for the 50 unsubmitted rows before retrying
    expect(button('仅重试失败与未提交行（50 人）', page).disabled).toBe(true);
    button('为待重试行重新生成随机密码', page).click();
    await nextTick();
    button('仅重试失败与未提交行（50 人）', page).click();
    await vi.waitFor(() => expect(importCalls).toHaveLength(3));
    expect(preflightCalls).toBe(2);
    expect(importCalls[2]?.items).toHaveLength(50);
    expect(importCalls[2]?.items[0]?.username).toBe('unk250_201');
    expect(importCalls[2]?.items[49]?.username).toBe('unk250_250');
  },
);

it('expires halted preview passwords after 5 minutes even when chunk 1 itself mismatches (0 confirmed) and blocks late confirmed download on draft change', async () => {
  vi.useFakeTimers();
  const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});

  fetchResponse.mockImplementation(async (request) => {
    const path = new URL(request.url).pathname;
    if (path === '/api/admin/users/import/check') return emptyPreflight();
    if (path === '/api/admin/users/import') {
      // Chunk 1 mismatches -> 0 confirmed, 100 unknown, 50 unsubmitted
      return created({ created_count: 0, items: [] });
    }
    throw new Error(`Unexpected path ${path}`);
  });

  const { page } = await mountGenerator();
  const names = Array.from({ length: 150 }, (_, i) => `c1mis_${String(i + 1).padStart(3, '0')}`);
  fill('#generate-usernames', names.join('\n'));
  await vi.waitFor(() => expect(page.textContent).toContain('共 150 个'));

  button('确认导入', page).click();
  await vi.waitFor(() => expect(page.textContent).toContain('结果未知 100'));
  expect(page.textContent).toContain('未提交 50');
  // Page 1 rows (1..20) are all in unknown chunk 1 -> their passwords are ALREADY wiped immediately!
  expect(page.querySelectorAll('tbody code')).toHaveLength(0);

  // Advance 5 minutes -> remaining unsubmitted chunk 2 passwords also expire cleanly!
  vi.advanceTimersByTime(randomResultLifetime);
  await nextTick();
  expect(button('仅重试失败与未提交行（50 人）', page).disabled).toBe(true);
  expect(button('为待重试行重新生成随机密码', page)).toBeTruthy();
  expect(clickSpy).not.toHaveBeenCalled();
});

it('blocks in-flight confirmed sensitive download if draft policy changes while awaiting /api/users/me', async () => {
  const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
  let resolveMe!: (res: Response) => void;
  const importCalls: ImportRequest[] = [];
  let failSecond = true;

  fetchResponse.mockImplementation(async (request) => {
    const path = new URL(request.url).pathname;
    if (path === '/api/users/me') {
      return new Promise((resolve) => {
        resolveMe = resolve;
      });
    }
    if (path === '/api/admin/users/import/check') return emptyPreflight();
    if (path === '/api/admin/users/import') {
      const body: ImportRequest = await request.json();
      importCalls.push(body);
      if (failSecond && importCalls.length === 2) {
        return Response.json({ code: 'USER_ALREADY_EXISTS' }, { status: 409 });
      }
      return created({
        created_count: body.items.length,
        items: body.items.map((item, idx) => ({
          user: {
            id: importCalls.length * 1000 + idx + 1,
            username: item.username,
            nickname: item.username,
            password_initialized: false,
          },
        })),
      });
    }
    throw new Error(`Unexpected path ${path}`);
  });

  const { page } = await mountGenerator();
  const names = Array.from({ length: 250 }, (_, i) => `race_${String(i + 1).padStart(3, '0')}`);
  fill('#generate-usernames', names.join('\n'));
  await vi.waitFor(() => expect(page.textContent).toContain('共 250 个'));

  button('确认导入', page).click();
  await vi.waitFor(() => expect(button('仅重试失败与未提交行（150 人）', page)).toBeTruthy());

  // Navigate preview paginator to page 6 (rows 101..120) and verify row 101 plaintext IS visible
  await goToPreviewPage6(page);
  await vi.waitFor(() => expect(page.textContent).toContain('race_101'));
  expect(page.querySelectorAll('tbody code').length).toBeGreaterThan(0);

  button('下载随机初始值 Excel', page).click();
  await vi.waitFor(() => expect(button('确认下载')).toBeTruthy());
  button('确认下载').click();
  await vi.waitFor(() =>
    expect(
      fetchResponse.mock.calls.some(([req]) => new URL(req.url).pathname === '/api/users/me'),
    ).toBe(true),
  );

  // Mutate policy while halted and /api/users/me is in flight -> blocks download AND wipes row 101 plaintext immediately
  button('首次登录需要修改密码', page).click();
  resolveMe(ok(actor));
  await nextTick();
  await Promise.resolve();

  expect(clickSpy).not.toHaveBeenCalled();
  expect(page.querySelector('button[aria-label="下载随机初始值 Excel"]')).toBeNull();
  expect(page.querySelectorAll('tbody code')).toHaveLength(0);
  expect(button('仅重试失败与未提交行（150 人）', page).disabled).toBe(true);

  // Explicit regeneration re-enables retry for ONLY the 150 failed+unsubmitted rows
  failSecond = false;
  button('为待重试行重新生成随机密码', page).click();
  await nextTick();
  button('仅重试失败与未提交行（150 人）', page).click();
  await vi.waitFor(() => expect(importCalls).toHaveLength(4));
  expect(importCalls.slice(2).map((c) => c.items.length)).toEqual([100, 50]);
  expect(importCalls[2]?.items[0]?.username).toBe('race_101');
  expect(importCalls[3]?.items[49]?.username).toBe('race_250');
});

it.each([
  ['same-id-revoked', { ...actor, perms: [] }],
  ['different-id', { ...actor, id: 999, username: 'other_admin' }],
] as const)(
  'wipes halted row-101 preview plaintext and blocks retry when live /api/users/me returns %s while local actor is unchanged',
  async (_label, mePayload) => {
    const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
    const importCalls: ImportRequest[] = [];

    fetchResponse.mockImplementation(async (request) => {
      const path = new URL(request.url).pathname;
      if (path === '/api/users/me') return ok(mePayload);
      if (path === '/api/admin/users/import/check') return emptyPreflight();
      if (path === '/api/admin/users/import') {
        const body: ImportRequest = await request.json();
        importCalls.push(body);
        if (importCalls.length === 2) {
          return Response.json({ code: 'USER_ALREADY_EXISTS' }, { status: 409 });
        }
        return created({
          created_count: body.items.length,
          items: body.items.map((item, idx) => ({
            user: {
              id: idx + 1,
              username: item.username,
              nickname: item.username,
              password_initialized: false,
            },
          })),
        });
      }
      throw new Error(`Unexpected path ${path}`);
    });

    const { page } = await mountGenerator();
    const names = Array.from({ length: 250 }, (_, i) => `auth_${String(i + 1).padStart(3, '0')}`);
    fill('#generate-usernames', names.join('\n'));
    await vi.waitFor(() => expect(page.textContent).toContain('共 250 个'));

    button('确认导入', page).click();
    await vi.waitFor(() => expect(button('仅重试失败与未提交行（150 人）', page)).toBeTruthy());

    // Paginate to row 101 and verify plaintext is present BEFORE live /api/users/me rejection
    await goToPreviewPage6(page);
    await vi.waitFor(() => expect(page.textContent).toContain('auth_101'));
    expect(page.querySelectorAll('tbody code').length).toBeGreaterThan(0);

    // Local auth.state.user stays unchanged; trigger confirmed download -> /api/users/me rejects
    button('下载随机初始值 Excel', page).click();
    await vi.waitFor(() => expect(button('确认下载')).toBeTruthy());
    button('确认下载').click();
    await vi.waitFor(() =>
      expect(
        fetchResponse.mock.calls.some(([req]) => new URL(req.url).pathname === '/api/users/me'),
      ).toBe(true),
    );
    await nextTick();
    await Promise.resolve();

    expect(clickSpy).not.toHaveBeenCalled();
    expect(page.querySelectorAll('tbody code')).toHaveLength(0);
    expect(page.querySelector('button[aria-label="仅重试失败与未提交行（150 人）"]')).toBeNull();
    expect(page.querySelector('button[aria-label="下载随机初始值 Excel"]')).toBeNull();
    expect(importCalls).toHaveLength(2);
  },
);

it('wipes halted row-101 preview plaintext on dismissing confirmed result and requires explicit regeneration before retrying 150 rows', async () => {
  const importCalls: ImportRequest[] = [];
  let failSecond = true;

  fetchResponse.mockImplementation(async (request) => {
    const path = new URL(request.url).pathname;
    if (path === '/api/admin/users/import/check') return emptyPreflight();
    if (path === '/api/admin/users/import') {
      const body: ImportRequest = await request.json();
      importCalls.push(body);
      if (failSecond && importCalls.length === 2) {
        return Response.json({ code: 'USER_ALREADY_EXISTS' }, { status: 409 });
      }
      return created({
        created_count: body.items.length,
        items: body.items.map((item, idx) => ({
          user: {
            id: importCalls.length * 1000 + idx + 1,
            username: item.username,
            nickname: item.username,
            password_initialized: false,
          },
        })),
      });
    }
    throw new Error(`Unexpected path ${path}`);
  });

  const { page } = await mountGenerator();
  const names = Array.from({ length: 250 }, (_, i) => `dism_${String(i + 1).padStart(3, '0')}`);
  fill('#generate-usernames', names.join('\n'));
  await vi.waitFor(() => expect(page.textContent).toContain('共 250 个'));

  button('确认导入', page).click();
  await vi.waitFor(() => expect(button('仅重试失败与未提交行（150 人）', page)).toBeTruthy());

  // Paginate to row 101 and verify plaintext is present BEFORE clicking 关闭结果
  await goToPreviewPage6(page);
  await vi.waitFor(() => expect(page.textContent).toContain('dism_101'));
  expect(page.querySelectorAll('tbody code').length).toBeGreaterThan(0);

  // Dismiss confirmed result -> immediately wipes halted preview passwords & disables direct retry
  button('关闭结果', page).click();
  await nextTick();
  expect(page.querySelectorAll('tbody code')).toHaveLength(0);
  expect(button('仅重试失败与未提交行（150 人）', page).disabled).toBe(true);

  // Explicit regeneration re-enables retry ONLY for the 150 failed+unsubmitted rows
  failSecond = false;
  button('为待重试行重新生成随机密码', page).click();
  await nextTick();
  expect(page.querySelectorAll('tbody code').length).toBeGreaterThan(0);
  button('仅重试失败与未提交行（150 人）', page).click();
  await vi.waitFor(() => expect(importCalls).toHaveLength(4));
  expect(importCalls.slice(2).map((c) => c.items.length)).toEqual([100, 50]);
  expect(importCalls[2]?.items[0]?.username).toBe('dism_101');
  expect(importCalls[3]?.items[49]?.username).toBe('dism_250');
});

it.each(['409', '503'] as const)(
  'allows MANUAL_PER_ROW retry without retaining old plaintext on 250-row chunk-2 %s (re-entering 150 or 50 passwords)',
  async (scenario) => {
    const importCalls: ImportRequest[] = [];
    let preflightCalls = 0;

    fetchResponse.mockImplementation(async (request) => {
      const path = new URL(request.url).pathname;
      if (path === '/api/admin/users/import/check') {
        preflightCalls += 1;
        return emptyPreflight();
      }
      if (path === '/api/admin/users/import') {
        const body: ImportRequest = await request.json();
        importCalls.push(body);
        if (importCalls.length === 2) {
          if (scenario === '409') {
            return Response.json({ code: 'USER_ALREADY_EXISTS', message: '冲突' }, { status: 409 });
          }
          return Response.json({ code: 'INTERNAL_ERROR' }, { status: 503 });
        }
        return created({
          created_count: body.items.length,
          items: body.items.map((item, idx) => ({
            user: {
              id: importCalls.length * 1000 + idx + 1,
              username: item.username,
              nickname: item.username,
              password_initialized: true,
            },
          })),
        });
      }
      throw new Error(`Unexpected path ${path}`);
    });

    const { page, notice } = await mountGenerator();
    await chooseMode('手动输入');
    const names = Array.from({ length: 250 }, (_, i) => `man250_${String(i + 1).padStart(3, '0')}`);
    const pwds = Array.from({ length: 250 }, (_, i) => `OldManual-${i + 1}!`);
    fill('#generate-usernames', names.join('\n'));
    fill(passwordField, pwds.join('\n'));
    button('载入预览列表', page).click();
    await vi.waitFor(() => expect(page.textContent).toContain('共 250 个'));
    expect(document.querySelector<HTMLTextAreaElement>(passwordField)?.value).toBe('');

    button('确认导入', page).click();
    const expectedRetryCount = scenario === '409' ? 150 : 50;
    await vi.waitFor(() =>
      expect(page.textContent).toContain(`绑定重试密码并重新导入（${expectedRetryCount} 人）`),
    );
    expect(importCalls.map((c) => c.items.length)).toEqual([100, 100]);

    // Wrong line count rejected with zero extra requests
    const retryField = 'textarea[aria-label="重试逐行密码"]';
    fill(retryField, 'OnlyOneLine-1!');
    button(`绑定重试密码并重新导入（${expectedRetryCount} 人）`, page).click();
    await vi.waitFor(() => expect(notice).toHaveBeenCalled());
    expect(importCalls).toHaveLength(2);
    expect(preflightCalls).toBe(1);

    // Re-enter exact expectedRetryCount fresh passwords -> submits ONLY failed/unsubmitted rows
    const retryPwds = Array.from({ length: expectedRetryCount }, (_, i) => `NewRetry-${i + 1}!`);
    fill(retryField, retryPwds.join('\n'));
    button(`绑定重试密码并重新导入（${expectedRetryCount} 人）`, page).click();

    const expectedTotalCalls = scenario === '409' ? 4 : 3;
    await vi.waitFor(() => expect(importCalls).toHaveLength(expectedTotalCalls));
    expect(preflightCalls).toBe(2);
    if (scenario === '409') {
      expect(importCalls.slice(2).map((c) => c.items.length)).toEqual([100, 50]);
      expect(importCalls[2]?.items[0]).toMatchObject({
        username: 'man250_101',
        password: 'NewRetry-1!',
      });
      expect(importCalls[3]?.items[49]).toMatchObject({
        username: 'man250_250',
        password: 'NewRetry-150!',
      });
    } else {
      expect(importCalls[2]?.items).toHaveLength(50);
      expect(importCalls[2]?.items[0]).toMatchObject({
        username: 'man250_201',
        password: 'NewRetry-1!',
      });
      expect(importCalls[2]?.items[49]).toMatchObject({
        username: 'man250_250',
        password: 'NewRetry-50!',
      });
    }
  },
);

it('suppresses late chunk-2 response and cancels chunk 3 when permission is revoked mid-flight', async () => {
  let resolveChunk2!: (res: Response) => void;
  const importCalls: ImportRequest[] = [];

  fetchResponse.mockImplementation(async (request) => {
    const path = new URL(request.url).pathname;
    if (path === '/api/admin/users/import/check') return emptyPreflight();
    if (path === '/api/admin/users/import') {
      const body: ImportRequest = await request.json();
      importCalls.push(body);
      if (importCalls.length === 1) {
        return created({
          created_count: body.items.length,
          items: body.items.map((item, idx) => ({
            user: {
              id: idx + 1,
              username: item.username,
              nickname: item.username,
              password_initialized: false,
            },
          })),
        });
      }
      return new Promise((resolve) => {
        resolveChunk2 = resolve;
      });
    }
    throw new Error(`Unexpected path ${path}`);
  });

  const { page, auth } = await mountGenerator();
  const names = Array.from({ length: 250 }, (_, i) => `rev250_${String(i + 1).padStart(3, '0')}`);
  fill('#generate-usernames', names.join('\n'));
  await vi.waitFor(() => expect(page.textContent).toContain('共 250 个'));

  button('确认导入', page).click();
  await vi.waitFor(() => expect(importCalls).toHaveLength(2));

  auth.state.user = { ...actor, perms: [] };
  resolveChunk2(
    created({
      created_count: 100,
      items: importCalls[1]!.items.map((item, idx) => ({
        user: {
          id: 200 + idx,
          username: item.username,
          nickname: item.username,
          password_initialized: false,
        },
      })),
    }),
  );
  await nextTick();
  await Promise.resolve();

  expect(importCalls).toHaveLength(2);
  expect(page.querySelectorAll('tbody code')).toHaveLength(0);
  expect(page.querySelector('button[aria-label="下载随机初始值 Excel"]')).toBeNull();
});

it('blocks invalid or cleared picker input and preserves local calendar & DST semantics', async () => {
  vi.stubEnv('TZ', 'America/New_York');
  vi.setSystemTime(new Date(2026, 2, 7, 2, 30, 43));

  let value: ImportRequest | undefined;
  fetchResponse.mockImplementation(async (request) => {
    const path = new URL(request.url).pathname;
    if (path === '/api/admin/users/import/check') return emptyPreflight();
    value = await request.json();
    return created({
      created_count: 1,
      items: [
        { user: { id: 81, username: 'first', nickname: '确认账号', password_initialized: false } },
      ],
    });
  });

  const { page } = await mountGenerator();
  expect(page.querySelector<HTMLInputElement>('#bulk-user-expiry')?.value).toBe('2026/03/08 03:00');
  expect(page.textContent).toContain('已顺延至首个有效分钟');

  fill('#generate-usernames', 'first');
  await vi.waitFor(() => expect(button('确认导入', page).disabled).toBe(false));

  fill('#bulk-user-expiry', '2026/03/08 02:30');
  await vi.waitFor(() => expect(button('确认导入', page).disabled).toBe(true));
  expect(page.textContent).not.toContain('已顺延至首个有效分钟');

  fill('#bulk-user-expiry', '2026/11/01 01:30');
  await vi.waitFor(() => expect(button('确认导入', page).disabled).toBe(false));
  expect(page.textContent).toContain('2026-11-01 01:30 America/New_York (UTC-04:00)');

  button('确认导入', page).click();
  await vi.waitFor(() => expect(value?.default_expire_at).toBe('2026-11-01T05:30:00.000Z'));
});

it('warns clearly on DB conflicts without showing unconfirmed-network error when submitting directly, uses concise button labels, and imports cleanly after removing conflicts', async () => {
  let preflightCalls = 0;
  const importCalls: ImportRequest[] = [];
  fetchResponse.mockImplementation(async (request) => {
    const path = new URL(request.url).pathname;
    if (path === '/api/admin/users/import/check') {
      preflightCalls += 1;
      const body = (await request.json()) as { items: Array<{ username: string }> };
      const existing = body.items
        .map((item) => item.username)
        .filter((name) => name === 'direct_001' || name === 'direct_105');
      return ok({
        existing_usernames: existing,
        existing_emails: [],
        existing_student_nos: [],
      });
    }
    if (path === '/api/admin/users/import') {
      const body = (await request.json()) as ImportRequest;
      importCalls.push(body);
      return created({
        created_count: body.items.length,
        items: body.items.map((item, index) => ({
          user: {
            id: importCalls.length * 1000 + index + 1,
            username: item.username,
            nickname: item.nickname ?? item.username,
            password_initialized: false,
          },
        })),
      });
    }
    throw new Error(`Unexpected path ${path}`);
  });

  const { page, notice } = await mountGenerator();
  const names = Array.from({ length: 150 }, (_, i) => `direct_${String(i + 1).padStart(3, '0')}`);
  fill('#generate-usernames', names.join('\n'));
  await vi.waitFor(() => expect(page.textContent).toContain('共 150 个'));

  // Multi-chunk button label is concise "确认导入" (never "确认分片导入")
  expect(page.textContent).not.toContain('确认分片导入');
  const firstCleanPassword = tableRowPasswords(page).direct_002;
  expect(firstCleanPassword).toMatch(/^[A-HJ-NP-Za-km-np-z2-9]{10}$/);

  // Click "确认导入" directly without running manual preflight first
  button('确认导入', page).click();
  await vi.waitFor(() => expect(page.textContent).toContain('库内冲突 2 行'));

  expect(preflightCalls).toBe(1);
  expect(importCalls).toHaveLength(0);
  expect(button('确认导入', page).disabled).toBe(true);
  expect(page.textContent).not.toContain('请求结果未确认');
  expect(page.textContent).not.toContain('一键移除库内冲突行');

  // Verify toast warns about DB conflict and NEVER reports unconfirmed network outcome
  const toasts = notice.mock.calls.map(
    ([payload]) => payload as { severity?: string; detail?: string; summary?: string },
  );
  expect(
    toasts.some(
      (item) =>
        item.severity === 'warn' &&
        `${item.summary ?? ''}${item.detail ?? ''}`.includes('2 行与库中已有账号冲突'),
    ),
  ).toBe(true);
  expect(
    toasts.some((item) => `${item.summary ?? ''}${item.detail ?? ''}`.includes('请求结果未确认')),
  ).toBe(false);

  // Remove conflicted rows via concise "一键移除冲突行" button and import remaining 148 rows
  button('一键移除冲突行', page).click();
  await vi.waitFor(() => expect(page.textContent).toContain('共 148 个'));
  expect(tableRowPasswords(page).direct_002).toBe(firstCleanPassword);
  expect(button('确认导入', page).disabled).toBe(false);

  button('确认导入', page).click();
  await vi.waitFor(() => expect(importCalls).toHaveLength(2));
  expect(preflightCalls).toBe(2);
  expect(importCalls.map((call) => call.items.length)).toEqual([100, 48]);
  expect(importCalls[0]?.items[0]?.username).toBe('direct_002');
  expect(importCalls[0]?.items[0]?.password).toBe(firstCleanPassword);
});

it('allows simple MANUAL_PER_ROW passwords, enforces non-echoing guardrails on load and retry, and displays relaxed guidance', async () => {
  const bodies: ImportRequest[] = [];
  let attempt = 0;
  fetchResponse.mockImplementation(async (request) => {
    const path = new URL(request.url).pathname;
    if (path === '/api/admin/users/import/check') return emptyPreflight();
    if (path === '/api/admin/users/import') {
      attempt += 1;
      const body = (await request.json()) as ImportRequest;
      bodies.push(body);
      if (attempt === 1) {
        return Response.json(
          { code: 'VALIDATION_FAILED', message: '昵称须为 2 至 32 个字符且不含控制字符' },
          { status: 400 },
        );
      }
      return created({
        created_count: body.items.length,
        items: body.items.map((item, idx) => ({
          user: {
            id: idx + 900,
            username: item.username,
            nickname: item.nickname ?? item.username,
            password_initialized: true,
          },
        })),
      });
    }
    throw new Error(`Unexpected path ${path}`);
  });

  const { page, notice } = await mountGenerator();
  await chooseMode('手动输入');
  await vi.waitFor(() => expect(page.textContent).toContain('手动密码不校验强密码复杂度'));

  // Reject reserved reset and control chars on load without sending requests or echoing plaintext
  fill('#generate-usernames', 'weak_u1\nweak_u2');
  fill(passwordField, '123456\n ReSeT ');
  button('载入预览列表', page).click();
  await vi.waitFor(() => expect(page.textContent).toContain('第 2 行密码不能使用保留值 reset。'));
  expect(bodies).toHaveLength(0);

  fill(passwordField, '123456\nsecret\tbad');
  button('载入预览列表', page).click();
  await vi.waitFor(() => expect(page.textContent).toContain('第 2 行密码不能包含控制字符。'));
  expect(page.textContent).not.toContain('secret\tbad');
  expect(bodies).toHaveLength(0);

  // Accept simple manual passwords (numeric + non-ASCII with space) and surface backend 400 serverMessage
  fill(passwordField, '123456\n密码 123');
  button('载入预览列表', page).click();
  await vi.waitFor(() => expect(page.textContent).toContain('共 2 个'));
  expect(page.textContent).not.toContain('123456');
  expect(page.textContent).not.toContain('密码 123');

  notice.mockClear();
  button('确认导入', page).click();
  await vi.waitFor(() =>
    expect(page.querySelector('[role="alert"]')?.textContent).toContain(
      '昵称须为 2 至 32 个字符且不含控制字符',
    ),
  );
  expect(bodies[0]?.items).toEqual([
    { username: 'weak_u1', password: '123456' },
    { username: 'weak_u2', password: '密码 123' },
  ]);
  const errorToasts = notice.mock.calls.map(
    ([payload]) => payload as { severity?: string; summary?: string; detail?: string },
  );
  expect(
    errorToasts.some(
      (item) =>
        item.severity === 'error' &&
        `${item.summary ?? ''}${item.detail ?? ''}`.includes(
          '昵称须为 2 至 32 个字符且不含控制字符',
        ),
    ),
  ).toBe(true);

  // Guardrail check also applies on halted MANUAL_PER_ROW retry without echoing secret
  const retryField = 'textarea[aria-label="重试逐行密码"]';
  notice.mockClear();
  fill(retryField, `${'z'.repeat(129)}\n123456`);
  await nextTick();
  button('绑定重试密码并重新导入（2 人）', page).click();
  await vi.waitFor(() => expect(notice).toHaveBeenCalled());
  const retryPayload = notice.mock.calls[0]?.[0] as
    | { summary?: string; detail?: string }
    | undefined;
  const retryErrText = `${retryPayload?.summary ?? ''}${retryPayload?.detail ?? ''}`;
  expect(retryErrText).toContain('128 个字符');
  expect(retryErrText).not.toContain('zzzzz');
  expect(bodies).toHaveLength(1);

  fill(retryField, '654321\nweak');
  await nextTick();
  button('绑定重试密码并重新导入（2 人）', page).click();
  await vi.waitFor(() => expect(bodies).toHaveLength(2));
  expect(bodies[1]?.items).toEqual([
    { username: 'weak_u1', password: '654321' },
    { username: 'weak_u2', password: 'weak' },
  ]);
});

it('surfaces backend 4xx serverMessage (with safe fallback) across chunk and preflight failures while keeping 5xx sanitized', async () => {
  let mode: 'preflight-400' | 'submit-preflight-400' | 'chunk-400-empty' | 'chunk-500' =
    'preflight-400';

  fetchResponse.mockImplementation(async (request) => {
    const path = new URL(request.url).pathname;
    if (path === '/api/admin/users/import/check') {
      if (mode === 'preflight-400') {
        return Response.json(
          { code: 'VALIDATION_FAILED', message: '导入冲突检查参数无效' },
          { status: 400 },
        );
      }
      if (mode === 'submit-preflight-400') {
        return Response.json(
          { code: 'VALIDATION_FAILED', message: '用户名格式未通过服务端校验' },
          { status: 400 },
        );
      }
      return emptyPreflight();
    }
    if (path === '/api/admin/users/import') {
      if (mode === 'chunk-400-empty') {
        return Response.json({ code: 'VALIDATION_FAILED' }, { status: 400 });
      }
      return Response.json(
        { code: 'INTERNAL_ERROR', message: 'postgres secret detail' },
        { status: 500 },
      );
    }
    throw new Error(`Unexpected path ${path}`);
  });

  const { page, notice } = await mountGenerator();
  fill('#generate-usernames', 'err_user_01');
  await vi.waitFor(() => expect(page.textContent).toContain('共 1 个'));

  // 1. Manual preflight 400 surfaces exact serverMessage
  notice.mockClear();
  button('检测冲突', page).click();
  await vi.waitFor(() =>
    expect(
      notice.mock.calls.some(([payload]) => {
        const toast = payload as { severity?: string; summary?: string; detail?: string };
        return (
          toast.severity === 'error' &&
          `${toast.summary ?? ''}${toast.detail ?? ''}` === '导入冲突检查参数无效'
        );
      }),
    ).toBe(true),
  );

  // 2. Submit-time preflight 400 preserves serverMessage through outer catch
  mode = 'submit-preflight-400';
  notice.mockClear();
  button('确认导入', page).click();
  await vi.waitFor(() =>
    expect(
      notice.mock.calls.some(([payload]) => {
        const toast = payload as { severity?: string; summary?: string; detail?: string };
        return (
          toast.severity === 'error' &&
          `${toast.summary ?? ''}${toast.detail ?? ''}` === '用户名格式未通过服务端校验'
        );
      }),
    ).toBe(true),
  );

  // 3. Chunk 400 without message falls back to safe VALIDATION_FAILED text (not generic retry)
  mode = 'chunk-400-empty';
  notice.mockClear();
  button('确认导入', page).click();
  await vi.waitFor(() =>
    expect(page.querySelector('[role="alert"]')?.textContent).toContain(
      '输入未通过服务端校验，请检查内容后重试。',
    ),
  );
  expect(page.querySelector('[role="alert"]')?.textContent).not.toContain('请求失败，请稍后重试');

  // 4. Chunk 500 never leaks backend internal message
  mode = 'chunk-500';
  button('清空列表', page).click();
  await nextTick();
  fill('#generate-usernames', 'err_user_02');
  await vi.waitFor(() => expect(page.textContent).toContain('共 1 个'));
  notice.mockClear();
  button('确认导入', page).click();
  await vi.waitFor(() =>
    expect(page.querySelector('[role="alert"]')?.textContent).toContain('响应超时或服务端异常'),
  );
  expect(page.textContent).not.toContain('postgres secret detail');
  expect(
    notice.mock.calls.some(([payload]) => {
      const toast = payload as { summary?: string; detail?: string };
      return `${toast.summary ?? ''}${toast.detail ?? ''}`.includes('postgres secret detail');
    }),
  ).toBe(false);
});

it('invalidates session and clears draft cleanly when a chunk fails with unhandled HTTP 401', async () => {
  fetchResponse.mockImplementation(async (request) => {
    const path = new URL(request.url).pathname;
    if (path === '/api/admin/users/import/check') return emptyPreflight();
    if (path === '/api/admin/users/import') {
      return Response.json({ code: 'AUTH_TOKEN_EXPIRED', message: '登录已过期' }, { status: 401 });
    }
    throw new Error(`Unexpected path ${path}`);
  });

  const { page, auth } = await mountGenerator();
  fill('#generate-usernames', 'auth_401_01');
  await vi.waitFor(() => expect(page.textContent).toContain('共 1 个'));
  const beforePwd = tableRowPasswords(page).auth_401_01;
  expect(beforePwd).toMatch(/^[A-HJ-NP-Za-km-np-z2-9]{10}$/);

  button('确认导入', page).click();
  await vi.waitFor(() => expect(auth.state.status).toBe('anonymous'));
  expect(page.textContent).not.toContain('片导入失败');
  expect(page.textContent).not.toContain(beforePwd);
});
