import { describe, expect, it } from 'vite-plus/test';
import {
  canModifyUser,
  canOpenAdminPage,
  hasAdminPermission,
  isTeacherOnlyAssigner,
} from './access';
import type { AuthUser } from '@/features/auth/session';
import { pageIds } from '@/theme/pages';
import { classicPages } from '@/themes/classic/registry';

function user(perms: string[], roles: string[] = [], id = 8): AuthUser {
  return {
    id,
    username: 'contest-admin',
    nickname: 'Contest Admin',
    password_initialized: true,
    roles,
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

  it('limits the dashboard and notice routes to their exact permissions and blocks ordinary users from admin pages', () => {
    expect(canOpenAdminPage(user(['monitor:view']), 'AdminDashboard')).toBe(true);
    expect(canOpenAdminPage(user(['monitor:manage']), 'AdminDashboard')).toBe(false);
    expect(canOpenAdminPage(user(['notice:manage']), 'AdminNotices')).toBe(true);
    expect(canOpenAdminPage(user(['notice:view']), 'AdminNotices')).toBe(false);
    const regularUser = user(
      ['user:update:nickname', 'problem:view', 'contest:view', 'notice:view'],
      ['user'],
    );
    expect(canOpenAdminPage(regularUser, 'AdminNotices')).toBe(false);
    expect(canOpenAdminPage(regularUser, 'AdminDashboard')).toBe(false);
  });

  it('registers only the approved V08D routes and defers system configuration', () => {
    expect(classicPages.AdminDashboard.path).toBe('/admin/dashboard');
    expect(classicPages.AdminNotices.path).toBe('/admin/notices');
    expect(pageIds).not.toContain('AdminConfig');
    expect(Object.values(classicPages).some(({ path }) => path === '/admin/config')).toBe(false);
  });
});

describe('user modification and teacher role assignment rules', () => {
  it('enforces high-over-low, allows peers, and blocks mutual edits between problem_editor and teacher', () => {
    const editor = user(['user:update'], ['problem_editor'], 10);
    const teacher = user(['user:update', 'role:assign'], ['teacher'], 11);
    const admin = user(['user:update', 'role:assign'], ['admin'], 12);

    // problem_editor can edit lower ranks and peer problem_editor, but NOT teacher (including disabled teacher)
    expect(canModifyUser(editor, { id: 1, roles: ['user'], max_role_rank: 0 })).toBe(true);
    expect(canModifyUser(editor, { id: 2, roles: ['collaborator'], max_role_rank: 1 })).toBe(true);
    expect(canModifyUser(editor, { id: 3, roles: ['problem_editor'], max_role_rank: 3 })).toBe(
      true,
    );
    expect(canModifyUser(editor, { id: 4, roles: ['teacher'], max_role_rank: 2 })).toBe(false);
    expect(canModifyUser(editor, { id: 5, roles: ['user'], max_role_rank: 2 })).toBe(false);
    expect(
      canModifyUser(editor, { id: 6, roles: ['problem_editor', 'teacher'], max_role_rank: 3 }),
    ).toBe(false);
    expect(canModifyUser(editor, { id: 7, roles: ['admin'], max_role_rank: 4 })).toBe(false);

    // teacher can edit user/collaborator/peer teacher, but NOT problem_editor/admin
    expect(canModifyUser(teacher, { id: 1, roles: ['user'], max_role_rank: 0 })).toBe(true);
    expect(canModifyUser(teacher, { id: 2, roles: ['teacher'], max_role_rank: 2 })).toBe(true);
    expect(canModifyUser(teacher, { id: 3, roles: ['problem_editor'], max_role_rank: 3 })).toBe(
      false,
    );
    expect(canModifyUser(teacher, { id: 4, roles: ['admin'], max_role_rank: 4 })).toBe(false);

    // admin can edit both problem_editor and teacher, plus peer admin, but not sysadmin
    expect(canModifyUser(admin, { id: 3, roles: ['problem_editor'], max_role_rank: 3 })).toBe(true);
    expect(canModifyUser(admin, { id: 4, roles: ['teacher'], max_role_rank: 2 })).toBe(true);
    expect(canModifyUser(admin, { id: 5, roles: ['admin'], max_role_rank: 4 })).toBe(true);
    expect(canModifyUser(admin, { id: 6, roles: ['sysadmin'], max_role_rank: 5 })).toBe(false);

    expect(isTeacherOnlyAssigner(teacher)).toBe(true);
    expect(isTeacherOnlyAssigner(admin)).toBe(false);
    expect(isTeacherOnlyAssigner(editor)).toBe(false);

    // Server-computed can_update governs mixed disabled bindings (enabled problem_editor + disabled teacher)
    expect(
      canModifyUser(editor, {
        id: 30,
        roles: ['problem_editor'],
        max_role_rank: 3,
        can_update: false,
      }),
    ).toBe(false);
    expect(
      canModifyUser(editor, {
        id: 31,
        roles: ['problem_editor'],
        max_role_rank: 3,
        can_update: true,
      }),
    ).toBe(true);
    const dual = user(['user:update'], ['problem_editor', 'teacher'], 13);
    expect(
      canModifyUser(dual, {
        id: 30,
        roles: ['problem_editor'],
        max_role_rank: 3,
        can_update: true,
      }),
    ).toBe(true);
    const readOnlyEditor = user(['user:view:all'], ['problem_editor'], 14);
    expect(
      canModifyUser(readOnlyEditor, {
        id: 31,
        roles: ['problem_editor'],
        max_role_rank: 3,
        can_update: true,
      }),
    ).toBe(false);
  });
});
