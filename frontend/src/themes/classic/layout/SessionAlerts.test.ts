import { afterEach, expect, it, vi } from 'vite-plus/test';
import { h, type Component } from 'vue';
import { createMemoryHistory } from 'vue-router';
import { createRheniumApp } from '@/app/createApp';
import type { AuthApi } from '@/features/auth/session';
import { useAdminAction, useAdminQuery } from '@/features/admin/requests';
import { unwrap } from '@/api/errors';
import { contestAlertsKey } from '@/features/contests/alerts';
import { useNotify } from '@/shared/notify';

let mounted: ReturnType<typeof createRheniumApp> | undefined;
let root: HTMLElement | undefined;

afterEach(() => {
  mounted?.app.unmount();
  root?.remove();
  mounted = undefined;
  root = undefined;
  vi.restoreAllMocks();
});

function failure(status: number, message: string) {
  return unwrap({
    response: new Response(null, { status }),
    error: { code: 'VALIDATION_FAILED', message },
  });
}

async function start(api: Partial<AuthApi>, component: Component) {
  mounted = createRheniumApp(createMemoryHistory(), {
    getCurrentUser: vi.fn(async () => {
      throw new Error('offline');
    }),
    login: vi.fn(),
    register: vi.fn(),
    logout: vi.fn(),
    firstPassword: vi.fn(),
    changePassword: vi.fn(),
    ...api,
  });
  mounted.router.addRoute({
    path: '/notification-test',
    component,
    meta: {
      pageId: 'Login',
      authLayout: true,
      guestOnly: true,
      requiresAuth: false,
      portalLayout: false,
    },
  });
  await mounted.router.push('/notification-test');
  root = document.createElement('div');
  document.body.append(root);
  mounted.app.mount(root);
  return mounted;
}

function stack() {
  const containers = document.querySelectorAll('.p-toast');
  expect(containers).toHaveLength(2);
  const topCenter = document.querySelectorAll('.p-toast.rhenium-toast-root');
  const bottomRight = document.querySelectorAll('.p-toast.rhenium-contest-alert-toast');
  expect(topCenter).toHaveLength(1);
  expect(bottomRight).toHaveLength(1);
  const [toast] = topCenter;
  expect(toast?.classList.contains('p-toast-top-center')).toBe(true);
  expect(bottomRight[0]?.classList.contains('p-toast-bottom-right')).toBe(true);
  if (!toast) throw new Error('Toast did not mount');
  return toast;
}

function contestStack() {
  const toast = document.querySelector('.p-toast.rhenium-contest-alert-toast');
  if (!toast) throw new Error('Contest alert Toast did not mount');
  return toast;
}

const matchingToast = (text: string) =>
  Array.from(stack().querySelectorAll('[role="alert"]')).filter((item) =>
    item.textContent?.includes(text),
  );

function click(text: string, parent: ParentNode = document) {
  const button = Array.from(parent.querySelectorAll('button')).find(
    (item) => item.textContent?.trim() === text,
  );
  if (!button) throw new Error(`Missing button ${text}`);
  button.click();
}

it('stacks restore, logout and operation alerts in one container and clears each session alert independently', async () => {
  const currentUser = {
    id: 8,
    username: 'editor',
    nickname: 'Editor',
    password_initialized: true,
    roles: [],
    perms: [],
    profile: {},
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
    stats: { ac_count: 0, solved_count: 0, submission_count: 0 },
  };
  const restore = vi
    .fn<AuthApi['getCurrentUser']>()
    .mockRejectedValueOnce(new Error('offline'))
    .mockResolvedValue(currentUser);
  const logout = vi
    .fn<AuthApi['logout']>()
    .mockRejectedValueOnce(new Error('offline'))
    .mockResolvedValue(undefined);
  const { auth, app } = await start(
    { getCurrentUser: restore, logout },
    { render: () => h('div', '页面') },
  );
  const remove = vi.spyOn(app.config.globalProperties.$toast, 'remove');
  const removeGroup = vi.spyOn(app.config.globalProperties.$toast, 'removeGroup');
  await vi.waitFor(() => expect(matchingToast('无法确认登录状态')).toHaveLength(1));
  app.runWithContext(useNotify).error('请求失败');
  await vi.waitFor(() => expect(matchingToast('请求失败')).toHaveLength(1));
  const [restoreAlert] = matchingToast('无法确认登录状态');
  expect(restoreAlert?.parentElement).toBe(matchingToast('请求失败')[0]?.parentElement);
  click('重试', restoreAlert);
  await vi.waitFor(() => expect(matchingToast('无法确认登录状态')).toHaveLength(0));
  expect(restore).toHaveBeenCalledTimes(2);
  expect(matchingToast('请求失败')).toHaveLength(1);

  await auth.logout();
  await vi.waitFor(() => expect(matchingToast('服务端会话撤销未确认')).toHaveLength(1));
  const [logoutAlert] = matchingToast('服务端会话撤销未确认');
  expect(logoutAlert?.parentElement).toBe(matchingToast('请求失败')[0]?.parentElement);
  click('重试退出', logoutAlert);
  await vi.waitFor(() => expect(matchingToast('服务端会话撤销未确认')).toHaveLength(0));
  expect(logout).toHaveBeenCalledTimes(2);
  expect(matchingToast('请求失败')).toHaveLength(1);
  expect(remove).toHaveBeenCalledTimes(2);
  expect(remove).not.toHaveBeenCalledWith(expect.objectContaining({ summary: '请求失败' }));
  expect(removeGroup).not.toHaveBeenCalled();
  expect(contestStack().querySelectorAll('[role="alert"]')).toHaveLength(0);
});

it('keeps the dedicated bottom-right contest alert stack strictly isolated from TopCenter operation and session toasts', async () => {
  const { app } = await start({}, { render: () => h('div', '页面') });
  await vi.waitFor(() => expect(matchingToast('无法确认登录状态')).toHaveLength(1));
  app.runWithContext(useNotify).error('普通操作失败');
  await vi.waitFor(() => expect(matchingToast('普通操作失败')).toHaveLength(1));

  const alerts = app._context.provides[contestAlertsKey as symbol] as
    | { toastGroup: string; openAlertTarget: (msg: unknown) => void }
    | undefined;
  expect(alerts?.toastGroup).toBeTruthy();

  const contestMsg = {
    group: alerts!.toastGroup,
    severity: 'warn' as const,
    summary: '新比赛公告',
    detail: '「B 题样例说明更新」已发布，请注意查看。',
    closable: true,
    data: {
      kind: 'contest-announcement',
      contestId: 7,
      actionLabel: '查看公告',
      target: '/notification-test',
      targetKey: 'ann:7:1',
    },
  };
  app.config.globalProperties.$toast.add(contestMsg);

  await vi.waitFor(() => {
    const contestItems = contestStack().querySelectorAll('[role="alert"]');
    expect(contestItems).toHaveLength(1);
    expect(contestItems[0]?.textContent).toContain('新比赛公告');
    expect(contestItems[0]?.textContent).toContain('查看公告');
  });
  expect(matchingToast('新比赛公告')).toHaveLength(0);
  expect(contestStack().textContent).not.toContain('无法确认登录状态');
  expect(contestStack().textContent).not.toContain('普通操作失败');

  click('查看公告', contestStack());
  await vi.waitFor(() => expect(contestStack().querySelectorAll('[role="alert"]')).toHaveLength(0));
  expect(matchingToast('无法确认登录状态')).toHaveLength(1);
  expect(matchingToast('普通操作失败')).toHaveLength(1);
});

it('lets the admin request owner emit once, exposes safe reasons and supports contextual error ownership', async () => {
  const reason = '时间限制需在 100 至 30000 ms 之间';
  const { app } = await start(
    {},
    {
      setup() {
        const validation = useAdminAction();
        const query = useAdminQuery(async () => failure(500, 'private SQL'));
        const contextual = useAdminAction({ notifyError: false });
        return () => [
          h('button', { onClick: () => validation.run(async () => failure(400, reason)) }, '保存'),
          h('button', { onClick: () => query.load() }, '加载'),
          h(
            'button',
            { onClick: () => contextual.run(async () => failure(400, 'handled elsewhere')) },
            '编译',
          ),
        ];
      },
    },
  );
  const added = vi.spyOn(app.config.globalProperties.$toast, 'add');
  await vi.waitFor(() => expect(document.body.textContent).toContain('保存'));
  click('保存');
  await vi.waitFor(() => expect(matchingToast(reason)).toHaveLength(1));
  expect(added).toHaveBeenCalledTimes(1);
  click('加载');
  await vi.waitFor(() => expect(matchingToast('请求失败，请稍后重试')).toHaveLength(1));
  expect(document.body.textContent).not.toContain('private SQL');
  click('编译');
  await vi.waitFor(() => expect(added).toHaveBeenCalledTimes(2));
  expect(matchingToast('handled elsewhere')).toHaveLength(0);
});
