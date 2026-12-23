import { afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import { createAuthSession } from '@/features/auth/session';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import UserImport from './UserImport.vue';

let app: App | undefined;
let root: HTMLElement | undefined;
afterEach(() => {
  app?.unmount();
  root?.remove();
});

it('places the workbook mode and expiry controls in the upload card with no per-row mode', async () => {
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
  const select = root.querySelector<HTMLElement>('.p-fileupload #import-user-mode');
  if (!select) throw new Error('Missing workbook mode Select');
  expect(root.querySelector('.p-fileupload input[type="date"]')).toBeTruthy();
  expect(
    root.querySelector<HTMLButtonElement>('.p-fileupload button[aria-label="解析文件"]')?.disabled,
  ).toBe(true);
  select.click();
  await vi.waitFor(() => {
    expect(
      [...document.querySelectorAll('[role="option"]')].map((item) => item.textContent?.trim()),
    ).toEqual(['逐人随机密码', '固定初始密码', '自定义统一密码']);
  });
});
