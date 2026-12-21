import { afterEach, expect, it } from 'vite-plus/test';
import { createApp, h, nextTick, ref, type App } from 'vue';
import PrimeVue from 'primevue/config';
import type { AdminUser } from '@/features/admin/api';
import UserListRowDetails from './UserListRowDetails.vue';

const fixture: AdminUser = {
  id: 7,
  username: 'synthetic',
  nickname: '测试用户',
  created_at: '2025-04-02T12:00:00Z',
  updated_at: '2025-04-02T12:00:00Z',
  is_disabled: false,
  password_initialized: true,
  profile: {},
  roles: [],
};

let app: App | undefined;
let host: HTMLElement | undefined;

function renderUser(user: AdminUser) {
  const current = ref(user);
  host = document.createElement('div');
  document.body.append(host);
  app = createApp({ setup: () => () => h(UserListRowDetails, { user: current.value }) });
  app.use(PrimeVue, { unstyled: true });
  app.mount(host);
  const dialog = () => {
    const overlay = document.querySelector('[role="dialog"]');
    if (!overlay) throw new Error('User details dialog was not rendered');
    return overlay;
  };
  return { current, dialog };
}

afterEach(() => {
  app?.unmount();
  host?.remove();
});

it('renders an unapproved avatar URL as text, without creating an image or a link', async () => {
  const value = '//images.example.invalid/avatar.png';
  const { dialog } = renderUser({ ...fixture, avatar_url: value });
  await nextTick();
  expect(dialog().textContent).toContain(value);
  expect(dialog().textContent).toContain('头像不可用');
  expect(dialog().querySelector('a, img')).toBeNull();
});

it('falls back on a failed approved avatar and renders a different account’s approved avatar', async () => {
  const { current, dialog } = renderUser({
    ...fixture,
    avatar_url: '/api/uploads/avatar/fixture.png',
  });
  await nextTick();
  const image = dialog().querySelector('img');
  expect(image?.getAttribute('src')).toBe('/api/uploads/avatar/fixture.png');
  image?.dispatchEvent(new Event('error'));
  await nextTick();
  expect(dialog().querySelector('img')).toBeNull();
  expect(dialog().textContent).toContain('头像不可用');

  current.value = { ...fixture, id: 8, avatar_url: '/api/uploads/avatar/different.webp' };
  await nextTick();
  expect(dialog().querySelector('img')?.getAttribute('src')).toBe(
    '/api/uploads/avatar/different.webp',
  );
});
