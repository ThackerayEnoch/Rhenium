import { describe, expect, it } from 'vite-plus/test';
import { canOpenAdminPage, hasAdminPermission } from './access';
import type { AuthUser } from '@/features/auth/session';

function user(perms: string[]): AuthUser {
  return {
    id: 8,
    username: 'contest-admin',
    nickname: 'Contest Admin',
    password_initialized: true,
    roles: [],
    perms,
  };
}

describe('contest administration route access', () => {
  it('allows the create route only with contest creation permission', () => {
    expect(canOpenAdminPage(user(['contest:create']), 'NewContest')).toBe(true);
    expect(canOpenAdminPage(user(['contest:update']), 'NewContest')).toBe(false);
  });

  it('allows creator-level and global contest managers to enter core administration', () => {
    expect(canOpenAdminPage(user(['contest:update']), 'EditContest')).toBe(true);
    expect(canOpenAdminPage(user(['contest:update:all']), 'EditContest')).toBe(true);
    expect(hasAdminPermission(user(['contest:update']), 'contest:update:all')).toBe(false);
  });

  it('allows contest staff to open management and statistics routes', () => {
    expect(canOpenAdminPage(user(['contest:view:all']), 'AdminContests')).toBe(true);
    expect(canOpenAdminPage(user(['contest:update']), 'ContestStats')).toBe(true);
    expect(canOpenAdminPage(user([]), 'ContestStats')).toBe(false);
  });
});
