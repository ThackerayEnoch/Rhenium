import { afterEach, beforeEach, expect, it, vi } from 'vite-plus/test';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import { createApp, h, nextTick, type App } from 'vue';
import { createMemoryHistory, RouterView } from 'vue-router';
import { createAppRouter } from '@/app/routes';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession, type AuthApi } from '@/features/auth/session';
import { settingsGroups } from '@/features/admin/systemSettings/groups';
import AdminAside from '@/themes/classic/layout/admin/AdminAside.vue';
import BreadcrumbNav from '@/themes/classic/layout/admin/BreadcrumbNav.vue';

const mocks = vi.hoisted(() => ({ list: vi.fn(), upload: vi.fn(), save: vi.fn() }));
vi.mock('@/features/admin/systemSettings/api', () => ({
  listSettings: mocks.list,
  uploadBanner: mocks.upload,
  saveSetting: mocks.save,
}));

let app: App | undefined;
let root: HTMLDivElement;
const rows = [
  { key: 'site.basic', value: { site_name: '测试站点' } },
  { key: 'home.banners', value: { items: [{ image_url: '/api/uploads/site/example.png' }] } },
  { key: 'auth.policy', value: { allow_register: true, require_student_no: false } },
  {
    key: 'site.features',
    value: {
      allow_avatar_upload: true,
      allow_profile_update: true,
      allow_submission: true,
      allow_issue_feedback: true,
    },
  },
].map((row) => ({ ...row, revision: '101', is_public: true }));
beforeEach(() => {
  vi.resetAllMocks();
  mocks.list.mockResolvedValue(rows);
  root = document.createElement('div');
  document.body.append(root);
});
afterEach(() => {
  app?.unmount();
  app = undefined;
  root.remove();
});

async function mount(url: string, perms = ['system_config:view', 'system_config:update']) {
  const api: AuthApi = {
    getCurrentUser: vi.fn(async () => {
      throw new Error('Keep the login summary');
    }),
    login: vi.fn(async () => ({
      id: 1,
      username: 'editor',
      nickname: 'Editor',
      roles: [],
      perms,
      password_initialized: true,
    })),
    logout: vi.fn(),
    register: vi.fn(),
    firstPassword: vi.fn(),
    changePassword: vi.fn(),
  };
  const auth = createAuthSession(api);
  await auth.login({ username: 'editor', password: 'fixture' });
  const router = createAppRouter(auth, createMemoryHistory());
  await router.push(url);
  app = createApp({
    render: () => h('div', [h('aside', [h(AdminAside)]), h(BreadcrumbNav), h(RouterView)]),
  });
  app.provide(authSessionKey, auth).use(router).use(PrimeVue).use(ToastService).mount(root);
  return router;
}

function header(title: string) {
  return [...root.querySelectorAll<HTMLButtonElement>('.p-accordionheader')].find((button) =>
    button.textContent?.includes(title),
  );
}

it.each([
  ['/admin/system-settings', '站点基础'],
  ['/admin/system-settings/site', '站点基础'],
  ['/admin/system-settings/banners', '首页 Banner'],
  ['/admin/system-settings/registration', '注册策略'],
  ['/admin/system-settings/features', '功能开关'],
])('expands the matching group on %s and renders a single settings entry', async (path, title) => {
  await mount(path);
  await vi.waitFor(() => expect(header(title)?.getAttribute('aria-expanded')).toBe('true'));
  expect(root.querySelectorAll('.p-accordionheader')).toHaveLength(settingsGroups.length);
  expect(root.querySelectorAll('.p-accordionheader[aria-expanded="true"]')).toHaveLength(1);
  const links = root.querySelectorAll('aside a[href^="/admin/system-settings"]');
  expect(links).toHaveLength(1);
  expect(links[0]?.textContent).toContain('功能设置');
  expect(links[0]?.classList.contains('active-route')).toBe(true);
  expect(root.querySelector('[aria-label="管理面包屑"]')?.textContent).toMatch(
    /系统设置.*功能设置/,
  );
  expect(root.querySelector('details')).toBeNull();
});

it('preserves expanded panels and unsaved edits while navigating between settings links', async () => {
  const router = await mount('/admin/system-settings/site');
  await vi.waitFor(() => expect(root.querySelector('#settings-site-name')).toBeTruthy());
  const input = root.querySelector<HTMLInputElement>('#settings-site-name')!;
  input.value = '站点草稿';
  input.dispatchEvent(new Event('input', { bubbles: true }));
  await router.push('/admin/system-settings/banners');
  await nextTick();

  expect(header('首页 Banner')?.getAttribute('aria-expanded')).toBe('true');
  expect(header('站点基础')?.getAttribute('aria-expanded')).toBe('true');
  expect(root.querySelector<HTMLInputElement>('#settings-site-name')?.value).toBe('站点草稿');
  expect(mocks.list).toHaveBeenCalledOnce();
});

it('uses a basic PrimeVue picker and clears its selection for the same file to upload again', async () => {
  mocks.upload.mockResolvedValue('/api/uploads/site/new.png');
  await mount('/admin/system-settings/banners');
  await vi.waitFor(() => expect(root.querySelector('.p-fileupload-basic')).toBeTruthy());
  const input = root.querySelector<HTMLInputElement>('.p-fileupload-basic input[type="file"]')!;
  const file = new File(['png'], 'same.png', { type: 'image/png' });
  Object.defineProperty(input, 'files', { value: [file], configurable: true });
  input.dispatchEvent(new Event('change', { bubbles: true }));
  await vi.waitFor(() => {
    expect(mocks.upload).toHaveBeenCalledOnce();
    expect(root.querySelector<HTMLButtonElement>('.p-fileupload-basic button')?.disabled).toBe(
      false,
    );
  });
  input.dispatchEvent(new Event('change', { bubbles: true }));
  await vi.waitFor(() => expect(mocks.upload).toHaveBeenCalledTimes(2));
});

it('renders viewer fields in read-only mode and omits save and upload', async () => {
  await mount('/admin/system-settings/banners', ['system_config:view']);
  await vi.waitFor(() => expect(root.querySelector('fieldset')?.disabled).toBe(true));
  expect(header('首页 Banner')?.textContent).toContain('只读');
  expect(root.querySelector('.p-fileupload-basic')).toBeNull();
  expect(root.textContent).not.toContain('保存设置');
});

it('routes a write-only actor to Forbidden without reading settings', async () => {
  const router = await mount('/admin/system-settings/features', ['system_config:update']);
  expect(router.currentRoute.value.name).toBe('Forbidden');
  expect(mocks.list).not.toHaveBeenCalled();
  expect(root.querySelector('.p-accordion')).toBeNull();
});
