import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, nextTick, type App } from 'vue';
import { createMemoryHistory, createRouter, RouterView } from 'vue-router';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import type { CurrentUser } from '@/features/portal/api';
import PublicProfilePage from './PublicProfilePage.vue';
import ProfileSettingsPage from './ProfileSettingsPage.vue';

const fetchApi = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});

let app: App | undefined;
let root: HTMLElement | undefined;

afterEach(() => {
  app?.unmount();
  root?.remove();
  fetchApi.mockReset();
});
afterAll(() => vi.unstubAllGlobals());

const date = '2026-12-23T00:00:00Z';
const avatarUrl = '/api/uploads/avatar/new.png';

function result(data?: unknown) {
  return Response.json({ code: 'OK', data });
}

async function mountProfile(
  options: {
    path?: string;
    roles?: string[];
    policy?: 'open' | 'closed' | 'failed';
    canRename?: boolean;
  } = {},
) {
  const user: CurrentUser = {
    id: 8,
    username: 'reader',
    nickname: '小明',
    email: 'reader@example.test',
    password_initialized: true,
    roles: (options.roles ?? []).map((code) => ({ code, name: code })),
    perms: options.canRename ? ['user:update:nickname'] : [],
    profile: { school: '济南大学', real_name: '王小明', major: '隐藏的专业' },
    stats: { ac_count: 1, solved_count: 1, submission_count: 2 },
    created_at: date,
    updated_at: date,
  };
  let saved = user;
  fetchApi.mockImplementation(async (request) => {
    const { pathname } = new URL(request.url);
    if (pathname === '/api/users/8') return result(user);
    if (pathname === '/api/users/9') return result({ ...user, id: 9, nickname: '访客看到的昵称' });
    if (pathname === '/api/system/feature-policy') {
      if (options.policy === 'failed')
        return Response.json({ code: 'SERVICE_UNAVAILABLE' }, { status: 503 });
      const open = options.policy !== 'closed';
      return result({ allow_avatar_upload: open, allow_profile_update: open });
    }
    if (pathname === '/api/users/me/password' && request.method === 'PUT') return result();
    if (pathname === '/api/users/me/avatar' && request.method === 'POST') {
      saved = { ...saved, avatar_url: avatarUrl };
      return result({
        url: avatarUrl,
        filename: 'new.png',
        size_bytes: 10,
        content_type: 'image/png',
      });
    }
    if (pathname === '/api/users/me' && request.method === 'PUT') {
      const body: { nickname?: string; profile?: CurrentUser['profile'] } = await request.json();
      saved = {
        ...saved,
        nickname: body.nickname ?? saved.nickname,
        profile: { ...saved.profile, ...body.profile },
      };
      return result();
    }
    if (pathname === '/api/users/me') return result(saved);
    throw new Error(`Unexpected request: ${request.method} ${pathname}`);
  });
  const auth = createAuthSession(authApi);
  auth.state.status = 'authenticated';
  auth.state.user = user;
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/users/:userId', component: PublicProfilePage },
      { path: '/settings/profile', component: ProfileSettingsPage },
      { path: '/login', component: { render: () => null } },
    ],
  });
  await router.push(options.path ?? '/users/8');
  const page = document.createElement('div');
  root = page;
  document.body.append(page);
  app = createApp({ render: () => h(RouterView) })
    .use(router)
    .use(PrimeVue)
    .use(ToastService)
    .provide(authSessionKey, auth);
  const toast = vi.spyOn(app.config.globalProperties.$toast, 'add');
  app.mount(page);

  return { page, router, auth, toast };
}

function action(page: HTMLElement, text: string) {
  const button = Array.from(page.querySelectorAll('button')).find(
    (element) => element.textContent?.trim() === text,
  );
  if (!button) throw new Error(`Missing button: ${text}`);
  return button;
}

function selectTab(page: HTMLElement, label: string) {
  const tab = Array.from(page.querySelectorAll<HTMLElement>('.p-tabmenu [role="menuitem"]')).find(
    (element) => element.textContent?.trim() === label,
  );
  if (!tab) throw new Error(`Missing tab: ${label}`);
  tab.click();
}

function setInput(page: HTMLElement, id: string, value: string) {
  const input = page.querySelector<HTMLInputElement>(`#${id}`);
  if (!input) throw new Error(`Missing input: ${id}`);
  input.value = value;
  input.dispatchEvent(new Event('input', { bubbles: true }));
}

function submit(page: HTMLElement) {
  const form = page.querySelector<HTMLElement>('section:not([style*="display: none"]) form');
  if (!form) throw new Error('Missing active form');
  form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
}

function requests(method: string, path: string) {
  return fetchApi.mock.calls
    .map(([request]) => request)
    .filter((request) => request.method === method && new URL(request.url).pathname === path);
}

it('displays exactly five read-only fields and omits Security when viewing someone else', async () => {
  const { page } = await mountProfile({ path: '/users/9?tab=security' });
  await vi.waitFor(() => {
    expect(Array.from(page.querySelectorAll('dt'), (field) => field.textContent)).toEqual([
      '昵称',
      '学校',
      '姓名',
      '电子邮箱',
      '个人简介',
    ]);
  });
  expect(Array.from(page.querySelectorAll('dd'), (field) => field.textContent)).toEqual([
    '访客看到的昵称',
    '济南大学',
    '王小明',
    'reader@example.test',
    '—',
  ]);
  expect(page.textContent).not.toMatch(/安全设置|隐藏的专业|编辑资料|更改头像/);
  expect(requests('GET', '/api/system/feature-policy')).toHaveLength(0);
});

it.each(['sysadmin', 'admin', 'problem_editor', 'teacher'])(
  'keeps both controls enabled for %s when policy is closed or unreadable',
  async (role) => {
    const policy = role === 'teacher' ? 'failed' : 'closed';
    const { page } = await mountProfile({ roles: [role, 'user'], policy });
    await vi.waitFor(() => expect(requests('GET', '/api/system/feature-policy')).toHaveLength(1));
    await vi.waitFor(() => expect(action(page, '编辑资料').disabled).toBe(false));
    expect(action(page, '更改头像').disabled).toBe(false);
    action(page, '编辑资料').click();
    await nextTick();
    expect(page.querySelector<HTMLInputElement>('#profile-nickname')?.disabled).toBe(true);
  },
);

it.each([
  { role: 'user', policy: 'closed' },
  { role: 'collaborator', policy: 'closed' },
  { role: 'user', policy: 'failed' },
] as const)(
  'keeps both controls disabled for $role when policy is $policy',
  async ({ role, policy }) => {
    const { page, toast } = await mountProfile({ roles: [role], policy });
    await vi.waitFor(() => expect(toast).toHaveBeenCalled());
    expect(action(page, '编辑资料').disabled).toBe(true);
    expect(action(page, '更改头像').disabled).toBe(true);
  },
);

it('cancels drafts and updates the homepage and session after profile and avatar saves', async () => {
  const { page, auth } = await mountProfile({ canRename: true });
  await vi.waitFor(() => expect(action(page, '编辑资料').disabled).toBe(false));
  action(page, '编辑资料').click();
  await nextTick();
  setInput(page, 'profile-nickname', '未保存');
  action(page, '取消修改').click();
  await nextTick();
  expect(page.textContent).not.toContain('未保存');

  action(page, '编辑资料').click();
  await nextTick();
  setInput(page, 'profile-nickname', '新的昵称');
  setInput(page, 'profile-school', '新学校');
  submit(page);
  await vi.waitFor(() => expect(page.querySelector('h1')?.textContent).toBe('新的昵称'));
  expect(page.textContent).toContain('新学校');
  expect(auth.state.user?.nickname).toBe('新的昵称');
  expect(requests('PUT', '/api/users/me')).toHaveLength(1);

  const input = page.querySelector<HTMLInputElement>('input[type="file"]');
  if (!input) throw new Error('Missing avatar input');
  Object.defineProperty(input, 'files', {
    value: [new File(['avatar'], '我的矩形头像.png', { type: 'image/png' })],
  });
  input.dispatchEvent(new Event('change'));
  await nextTick();
  expect(page.querySelector('img[alt="头像预览"]')).not.toBeNull();
  action(page, '取消').click();
  await nextTick();
  expect(page.querySelector('img[alt="头像预览"]')).toBeNull();

  input.dispatchEvent(new Event('change'));
  await nextTick();
  action(page, '上传头像').click();
  await vi.waitFor(() => {
    const user = auth.state.user;
    expect(user && 'profile' in user && user.avatar_url).toBe(avatarUrl);
  });
  expect(page.querySelector('img[alt="用户头像"]')?.getAttribute('src')).toBe(avatarUrl);
  const avatarUploads = requests('POST', '/api/users/me/avatar');
  expect(avatarUploads).toHaveLength(1);
  const uploadedForm = await avatarUploads[0]?.formData();
  const uploadedEntry = uploadedForm?.get('file');
  expect(uploadedEntry instanceof File).toBe(true);
  if (uploadedEntry instanceof File) {
    expect(uploadedEntry.name).toMatch(/^avatar-8-\d+\.(?:webp|png)$/);
  }
});

it('preserves other edits when saving without nickname permission', async () => {
  const { page, auth } = await mountProfile({ roles: ['teacher', 'user'], policy: 'closed' });
  await vi.waitFor(() => expect(action(page, '编辑资料').disabled).toBe(false));
  action(page, '编辑资料').click();
  await nextTick();
  setInput(page, 'profile-nickname', '不能修改');
  setInput(page, 'profile-school', '新的学校');
  submit(page);
  await vi.waitFor(() => expect(page.textContent).toContain('新的学校'));
  expect(auth.state.user?.nickname).toBe('小明');
  expect(page.querySelector('h1')?.textContent).toBe('小明');
});

it('redirects a settings bookmark and syncs the inline tabs both ways with the URL', async () => {
  const { page, router } = await mountProfile({ path: '/settings/profile' });
  await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/users/8'));
  await vi.waitFor(() => expect(page.querySelector('.p-tabmenu [role="menuitem"]')).not.toBeNull());
  selectTab(page, '安全设置');
  await vi.waitFor(() => expect(router.currentRoute.value.fullPath).toBe('/users/8?tab=security'));
  expect(page.querySelector('#profile-current-password')).not.toBeNull();
  selectTab(page, '基本信息');
  await vi.waitFor(() => expect(router.currentRoute.value.fullPath).toBe('/users/8'));
  await router.replace('/users/8?tab=security');
  expect(page.querySelector('#profile-new-password')).not.toBeNull();
});

it('validates password confirmation and clears the session after one successful PUT', async () => {
  const { page, router, auth, toast } = await mountProfile({ path: '/users/8?tab=security' });
  await vi.waitFor(() => expect(page.querySelector('#profile-current-password')).not.toBeNull());
  setInput(page, 'profile-current-password', 'old.Password');
  setInput(page, 'profile-new-password', 'new.Password');
  setInput(page, 'profile-confirm-password', 'different.Password');
  submit(page);
  await vi.waitFor(() =>
    expect(toast).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error' })),
  );
  expect(requests('PUT', '/api/users/me/password')).toHaveLength(0);

  setInput(page, 'profile-confirm-password', 'new.Password');
  submit(page);
  await vi.waitFor(() =>
    expect(router.currentRoute.value.fullPath).toBe('/login?passwordChanged=1'),
  );
  expect(auth.state.status).toBe('anonymous');
  expect(auth.state.user).toBeNull();
  expect(requests('PUT', '/api/users/me/password')).toHaveLength(1);
});
