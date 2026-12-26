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
  max_role_rank: 0,
  can_update: true,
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

it('shows styled account status, all profile fields, semantic times and role labels', async () => {
  const { dialog } = renderUser({
    ...fixture,
    username: 'synthetic_long_field',
    email: 'fixture@example.invalid',
    student_no: '0012',
    is_disabled: true,
    password_initialized: false,
    profile: {
      school: '示例学校',
      major: '示例专业',
      real_name: '示例姓名',
      signature: '示例签名',
    },
    expire_at: '2025-05-09T12:00:00Z',
    last_login_at: '2025-04-01T12:00:00Z',
    roles: [{ code: 'user', name: '用户角色' }],
  });
  await nextTick();
  expect(dialog().querySelector('[data-pc-name="avatar"]')).toBeTruthy();
  expect(dialog().querySelector('[data-pc-name="divider"]')).toBeTruthy();
  expect(dialog().querySelectorAll('[data-pc-name="tag"]')).toHaveLength(4);
  expect(Array.from(dialog().querySelectorAll('time'), (time) => time.dateTime)).toEqual([
    '2025-05-09T12:00:00Z',
    fixture.created_at,
    fixture.updated_at,
    '2025-04-01T12:00:00Z',
  ]);
  for (const value of [
    'ID 7',
    '@synthetic_long_field',
    '测试用户',
    'fixture@example.invalid',
    '0012',
    '无头像',
    '示例学校',
    '示例专业',
    '示例姓名',
    '示例签名',
    '禁用',
    '待初始化',
    '已过期',
    '用户角色（user）',
    '显示时区',
  ]) {
    expect(dialog().textContent).toContain(value);
  }
});
