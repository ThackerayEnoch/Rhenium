import { computed } from 'vue';
import { settingsGroups } from '@/features/admin/systemSettings/groups';
import { useAuthSession } from '@/features/auth/injection';
import { canOpenAdminPage, hasAdminPermission, type AdminPage } from '@/features/admin/access';

interface AdminLeaf {
  label: string;
  icon: string;
  page: AdminPage;
  query?: Record<string, string>;
  permission?: string;
}

interface AdminSection {
  label: string;
  icon?: string;
  items: readonly (AdminSection | AdminLeaf)[];
}

type AdminMenuItem = AdminSection | AdminLeaf;

const sections: readonly AdminSection[] = [
  {
    label: '数据统计',
    items: [{ label: '仪表盘', icon: 'pi pi-chart-bar', page: 'AdminDashboard' }],
  },
  {
    label: '常规管理',
    items: [
      {
        label: '题目管理',
        icon: 'pi pi-book',
        items: [
          { label: '题目列表', icon: 'pi pi-list', page: 'AdminProblems' },
          { label: '创建题目', icon: 'pi pi-plus', page: 'NewProblem' },
          { label: '标签管理', icon: 'pi pi-tags', page: 'Tags' },
        ],
      },
      {
        label: '比赛管理',
        icon: 'pi pi-folder-open',
        items: [
          { label: '比赛列表', icon: 'pi pi-list', page: 'AdminContests' },
          { label: '创建比赛', icon: 'pi pi-plus', page: 'NewContest' },
        ],
      },
      {
        label: '用户管理',
        icon: 'pi pi-users',
        items: [
          { label: '用户列表', icon: 'pi pi-user', page: 'Users' },
          { label: '导入用户', icon: 'pi pi-upload', page: 'UserImport' },
          {
            label: '账号生成',
            icon: 'pi pi-plus',
            page: 'UserImport',
            query: { mode: 'generate' },
          },
          {
            label: '登录IP限制',
            icon: 'pi pi-shield',
            page: 'IpStrategies',
            permission: 'whitelist:view',
          },
          {
            label: '批量导入IP',
            icon: 'pi pi-file',
            page: 'IpStrategies',
            query: { mode: 'batch' },
            permission: 'whitelist:manage',
          },
          { label: '在线用户', icon: 'pi pi-globe', page: 'OnlineUsers' },
          { label: '登录日志', icon: 'pi pi-history', page: 'LoginLogs' },
        ],
      },
      { label: '代码重判', icon: 'pi pi-refresh', page: 'Rejudge' },
    ],
  },
  {
    label: '系统设置',
    icon: 'pi pi-cog',
    items: [
      ...settingsGroups.map(({ title, icon, page }) => ({ label: title, icon, page })),
      { label: '公告管理', icon: 'pi pi-megaphone', page: 'AdminNotices' },
      {
        label: '权限管理',
        icon: 'pi pi-lock',
        items: [
          {
            label: '用户角色管理',
            icon: 'pi pi-user',
            page: 'Roles',
            query: { mode: 'members' },
            permission: 'role:view:all',
          },
          { label: '角色管理', icon: 'pi pi-users', page: 'Roles' },
          { label: '权限项管理', icon: 'pi pi-lock', page: 'Permissions' },
        ],
      },
    ],
  },
];

function findTrail(items: readonly AdminMenuItem[], page: unknown): AdminMenuItem[] {
  for (const item of items) {
    if ('page' in item) {
      if (item.page === page) return [item];
    } else {
      const trail = findTrail(item.items, page);
      if (trail.length) return [item, ...trail];
    }
  }
  return [];
}

function firstLeaf(items: readonly AdminMenuItem[]): AdminLeaf | undefined {
  for (const item of items) {
    const page = 'page' in item ? item : firstLeaf(item.items);
    if (page) return page;
  }
}

export function adminMenuPage(page: unknown) {
  return page === 'EditProblem' || page === 'Testcases' ? 'AdminProblems' : page;
}

export function useAdminMenu() {
  const auth = useAuthSession();

  function visibleItems(items: readonly AdminMenuItem[]): AdminMenuItem[] {
    return items.flatMap((item): AdminMenuItem[] => {
      if ('page' in item) {
        const user = auth.state.user;
        return canOpenAdminPage(user, item.page) &&
          (!item.permission || hasAdminPermission(user, item.permission))
          ? [item]
          : [];
      }
      const children = visibleItems(item.items);
      return children.length ? [{ ...item, items: children }] : [];
    });
  }

  const menu = computed(() => visibleItems(sections));
  const firstPage = computed(() => firstLeaf(menu.value));
  const settingsLinks = computed(() =>
    settingsGroups.filter(({ page }) => canOpenAdminPage(auth.state.user, page)),
  );
  return {
    menu,
    firstPage,
    settingsLinks,
    trail: (page: unknown) => findTrail(menu.value, adminMenuPage(page)),
  };
}

export type { AdminMenuItem };
