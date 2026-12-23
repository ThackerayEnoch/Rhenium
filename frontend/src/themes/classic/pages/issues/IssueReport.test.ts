import ToastService from 'primevue/toastservice';
import { afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, nextTick, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import { authApi } from '@/features/auth/api';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession } from '@/features/auth/session';
import { listIssues } from '@/features/issues/api';
import type { Issue } from '@/features/issues/api';
import IssueReport from './IssueReport.vue';

vi.mock('@/features/issues/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/features/issues/api')>()),
  listIssues: vi.fn(),
}));
vi.mock('@/features/problems/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/features/problems/api')>()),
  listProblemTags: vi.fn(async () => []),
}));

function issue(id: number, title: string, status: number): Issue {
  return {
    id,
    title,
    status,
    author: { id: 1, username: 'alice', nickname: 'Alice' },
    comment_count: 0,
    created_at: '2026-01-03T12:00:00Z',
    is_visible: true,
    priority: 0,
    tags: [],
    updated_at: '2026-01-03T12:00:00Z',
    user_id: 1,
  };
}

let app: App | undefined;
let root: HTMLElement | undefined;

async function mountReport() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/issues', name: 'Issues', component: IssueReport },
      { path: '/issues/:issueId', component: { render: () => null } },
    ],
  });
  await router.push('/issues');
  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp(IssueReport)
    .use(router)
    .use(ToastService)
    .use(PrimeVue)
    .provide(authSessionKey, createAuthSession(authApi));
  app.mount(container);
  return container;
}

const latestQuery = () => vi.mocked(listIssues).mock.calls.at(-1)?.[0];
const switchInput = (page: HTMLElement) =>
  page.querySelector<HTMLInputElement>('[role="switch"][id="issue-show-closed"]');

function selectStatus(page: HTMLElement, label: string) {
  Array.from(page.querySelectorAll('button'))
    .find((button) => button.textContent?.trim() === label)
    ?.click();
}

afterEach(() => {
  app?.unmount();
  root?.remove();
  vi.mocked(listIssues).mockReset();
});

it('hides closed feedback by default and allows the switch or explicit closed status to show it', async () => {
  const open = issue(1, '当前开放的反馈', 0);
  const closed = issue(2, '已经关闭的反馈', 4);
  vi.mocked(listIssues).mockImplementation(async (query) => {
    let items = [open, closed];
    if (query.status === 4) items = [closed];
    if (query.exclude_closed) items = items.filter((item) => item.status !== 4);
    return { items, total: items.length, page: query.page ?? 1, page_size: 10 };
  });
  const page = await mountReport();
  await vi.waitFor(() => expect(page.textContent).toContain(open.title));
  expect(latestQuery()).toMatchObject({ page: 1, exclude_closed: true });
  expect(page.textContent).not.toContain(closed.title);

  const toggle = switchInput(page);
  expect(toggle?.checked).toBe(false);
  expect(toggle?.labels?.[0]?.textContent?.trim()).toBe('显示已关闭');
  toggle?.click();
  await vi.waitFor(() => expect(page.textContent).toContain(closed.title));
  expect(latestQuery()?.exclude_closed).toBeUndefined();
  expect(page.textContent).toContain(open.title);

  toggle?.click();
  await vi.waitFor(() => expect(latestQuery()?.exclude_closed).toBe(true));
  selectStatus(page, '已关闭');
  await vi.waitFor(() => expect(page.textContent).toContain(closed.title));
  expect(latestQuery()).toMatchObject({ status: 4, page: 1 });
  expect(latestQuery()?.exclude_closed).toBeUndefined();
  expect(page.textContent).not.toContain(open.title);
  selectStatus(page, '全部');
  await vi.waitFor(() => expect(page.textContent).toContain(open.title));
  expect(latestQuery()).toMatchObject({ status: undefined, exclude_closed: true, page: 1 });
});

it('resets to page one when the switch changes and discards results from the old page', async () => {
  const old = issue(3, '旧分页结果', 0);
  const current = issue(4, '新筛选结果', 4);
  type IssuePage = Awaited<ReturnType<typeof listIssues>>;
  let releaseOldPage: ((page: IssuePage) => void) | undefined;
  const pending = new Promise<IssuePage>((resolve) => {
    releaseOldPage = resolve;
  });
  vi.mocked(listIssues).mockImplementation((query) => {
    if (query.page === 2) return pending;
    return Promise.resolve({ items: [current], total: 25, page: 1, page_size: 10 });
  });
  const page = await mountReport();
  await vi.waitFor(() => expect(page.textContent).toContain(current.title));
  page.querySelector<HTMLButtonElement>('.p-paginator-next')?.click();
  await vi.waitFor(() => expect(latestQuery()).toMatchObject({ page: 2, exclude_closed: true }));

  switchInput(page)?.click();
  await vi.waitFor(() => {
    expect(latestQuery()).toMatchObject({ page: 1, exclude_closed: undefined });
    expect(page.textContent).toContain(current.title);
  });
  releaseOldPage?.({ items: [old], total: 25, page: 2, page_size: 10 });
  await pending;
  await nextTick();
  expect(page.textContent).toContain(current.title);
  expect(page.textContent).not.toContain(old.title);
  expect(page.textContent).toContain('当前显示 1-1');
});
