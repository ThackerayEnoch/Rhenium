import { expect, it } from 'vite-plus/test';
import type { AdminUser } from './api';
import { bulkResultAccounts } from './bulkUserResult';

const user: AdminUser = {
  id: 1,
  username: 'fixture_first',
  nickname: '=1+1',
  email: 'fixture@example.invalid',
  profile: { real_name: '内联夹具' },
  roles: [],
  password_initialized: false,
  is_disabled: false,
  updated_at: '2025-04-02T12:00:00Z',
  created_at: '2025-04-02T12:00:00Z',
};
const second = { ...user, id: 2, username: 'fixture_second', password_initialized: true };
const usernames = [user.username, second.username];
const payload = { created_count: 2, items: [{ user: second }, { user }] };

it('matches reordered confirmations and exports only the approved projection', () => {
  expect(bulkResultAccounts(usernames, payload)).toEqual([
    {
      id: 1,
      username: user.username,
      nickname: user.nickname,
      expire_at: null,
      need_change_password: true,
    },
    {
      id: 2,
      username: second.username,
      nickname: second.nickname,
      expire_at: null,
      need_change_password: false,
    },
  ]);
});

it('rejects unequal counts, duplicate IDs and usernames outside the submitted identities', () => {
  expect(bulkResultAccounts(usernames, { ...payload, created_count: 1 })).toBeNull();
  expect(
    bulkResultAccounts(usernames, {
      ...payload,
      items: [{ user }, { user: { ...second, id: user.id } }],
    }),
  ).toBeNull();
  expect(
    bulkResultAccounts(usernames, {
      ...payload,
      items: [{ user }, { user: { ...second, username: 'fixture_unknown' } }],
    }),
  ).toBeNull();
});
