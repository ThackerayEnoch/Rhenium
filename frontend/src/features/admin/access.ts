import type { AuthUser } from '@/features/auth/session';
import type { PageId } from '@/theme/pages';

const pagePermissions = {
  AdminProblems: ['problem:view:all'],
  NewProblem: ['problem:create'],
  EditProblem: ['problem:view:all'],
  Testcases: ['problem:testcase:manage', 'problem:testcase:manage:all'],
  Tags: ['tag:manage'],
  Rejudge: ['judge:rejudge'],
  AdminContests: ['contest:view:all', 'contest:create', 'contest:update', 'contest:update:all'],
  NewContest: ['contest:create'],
  EditContest: ['contest:update', 'contest:update:all'],
  ContestStats: ['contest:view:all', 'contest:create', 'contest:update', 'contest:update:all'],
  AdminDashboard: ['monitor:view'],
  AdminNotices: ['notice:view'],
  AdminSiteBasics: ['system_config:view'],
  AdminHomeBanners: ['system_config:view'],
  AdminRegistrationPolicy: ['system_config:view'],
  AdminFeaturePolicy: ['system_config:view'],
  Users: ['user:view:all'],
  UserImport: ['user:create'],
  IpStrategies: ['whitelist:view', 'whitelist:manage'],
  OnlineUsers: ['online:view'],
  LoginLogs: ['login_log:view'],
  Roles: ['role:view', 'role:view:all'],
  Permissions: ['perm:view'],
} as const satisfies Partial<Record<PageId, readonly string[]>>;

export type AdminPage = keyof typeof pagePermissions;

export function isAdminPage(page: unknown): page is AdminPage {
  return typeof page === 'string' && Object.hasOwn(pagePermissions, page);
}

const roleRankTable: Record<string, number> = {
  sysadmin: 5,
  admin: 4,
  problem_editor: 3,
  teacher: 2,
  collaborator: 1,
  user: 0,
};

export function roleRank(code: string): number {
  return roleRankTable[code] ?? 0;
}

export function maxRoleRank(roles: readonly (string | { code: string })[] | undefined): number {
  if (!roles?.length) return 0;
  let max = 0;
  for (const role of roles) {
    const rank = roleRank(typeof role === 'string' ? role : role.code);
    if (rank > max) max = rank;
  }
  return max;
}

export function isSysadmin(user: AuthUser | null): boolean {
  return !!user?.roles.some((role) => (typeof role === 'string' ? role : role.code) === 'sysadmin');
}

export function isAdmin(user: AuthUser | null): boolean {
  return !!user?.roles.some((role) => (typeof role === 'string' ? role : role.code) === 'admin');
}

export function hasAdminPermission(user: AuthUser | null, permission: string): boolean {
  return !!user && (user.perms.includes(permission) || isSysadmin(user));
}

export function canOpenAdminPage(user: AuthUser | null, page: AdminPage): boolean {
  if (page === 'Roles' && user?.perms.some((code) => code.startsWith('role:view:'))) return true;
  if (page === 'EditProblem' && !canUpdateProblem(user)) return false;
  return pagePermissions[page].some((code) => hasAdminPermission(user, code));
}

export function canUpdateProblem(user: AuthUser | null, owner?: number): boolean {
  return (
    hasAdminPermission(user, 'problem:update:all') ||
    (hasAdminPermission(user, 'problem:update') && (owner === undefined || user?.id === owner))
  );
}
