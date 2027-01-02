import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, nextTick, ref, type App } from 'vue';
import PrimeVue from 'primevue/config';
import ToastService from 'primevue/toastservice';
import type { ProblemStatistics } from '@/features/problems/api';
import ProblemStatement from './ProblemStatement.vue';

vi.mock('./ProblemSubmission.vue', () => ({ default: { render: () => null } }));

const fetchStatistics = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});

const problem = {
  id: 9,
  display_id: 'P1000',
  title: '闰年',
  examples: [],
  languages: [],
  tags: [],
  time_limit_ms: 1000,
  memory_limit_mb: 128,
  stack_limit_mb: 512,
  judge_mode: 'spj',
  judge_case_mode: 'fail_fast',
  creator_nickname: '  王小明  ',
  creator_username: ' author ',
};

function counts(id: number, ac: number): ProblemStatistics {
  return {
    problem_id: id,
    submission_count: 10,
    ac_count: ac,
    wa_count: 1,
    tle_count: 1,
    mle_count: 1,
    re_count: 1,
    ce_count: 1,
  };
}

function response(data: unknown) {
  return Response.json({ code: 'OK', data });
}

function deferredResponse() {
  let release: (value: Response) => void = () => {};
  const promise = new Promise<Response>((resolve) => {
    release = resolve;
  });
  return { promise, release };
}

let app: App | undefined;
let root: HTMLElement | undefined;

function unmount() {
  app?.unmount();
  app = undefined;
  root?.remove();
}

afterEach(() => {
  unmount();
  fetchStatistics.mockReset();
  vi.useRealTimers();
});

afterAll(() => vi.unstubAllGlobals());

function mountStatement() {
  const current = ref({ ...problem });
  const contestId = ref<number>();
  const page = document.createElement('div');
  root = page;
  document.body.append(page);
  app = createApp({
    render: () => h(ProblemStatement, { problem: current.value, contestId: contestId.value }),
  })
    .use(PrimeVue)
    .use(ToastService);
  const toast = vi.spyOn(app.config.globalProperties.$toast, 'add');
  app.mount(page);
  return { page, current, contestId, toast };
}

function acPercent(page: HTMLElement) {
  return page.querySelector('[aria-label="AC 占比"]')?.getAttribute('aria-valuetext');
}

it('preserves ordered tag colors, renders the creator, and shows six bars without a problem title', async () => {
  fetchStatistics.mockResolvedValueOnce(response(counts(9, 3)));
  const { page, current } = mountStatement();
  const metadata = [...page.querySelectorAll('h1 + div .p-tag')];
  expect(metadata.map((tag) => tag.textContent?.trim())).toEqual([
    '题目ID: P1000',
    '时间限制: 1 S',
    '空间限制: 128MiB',
    '判题模式: 特判',
    '类型: ACM',
  ]);
  expect(
    metadata.map((tag) => tag.className.match(/p-tag-(info|success|danger|warn)/)?.[1]),
  ).toEqual(['info', 'success', 'danger', 'info', 'warn']);
  expect(page.textContent).not.toContain('栈限制');
  expect(page.textContent).not.toContain('测试点模式');
  expect(page.querySelector('dl dt')?.textContent).toBe('出题人');
  expect(page.querySelector('dl dd')?.textContent?.trim()).toBe('王小明');
  const card = page.querySelector('section[aria-label="提交统计"]');
  expect(card?.textContent).not.toContain(problem.title);
  expect(card?.parentElement?.classList.contains('max-h-[calc(100vh-5.5rem)]')).toBe(true);
  expect(card?.parentElement?.classList.contains('lg:sticky')).toBe(true);
  expect(card?.parentElement?.classList.contains('fixed')).toBe(false);
  expect(page.firstElementChild?.classList.contains('max-w-[1440px]')).toBe(true);
  expect(page.firstElementChild?.classList.contains('mx-auto')).toBe(true);
  expect(page.firstElementChild?.classList.contains('lg:grid-cols-[minmax(0,1fr)_23rem]')).toBe(
    true,
  );
  expect(page.firstElementChild?.classList.contains('xl:grid-cols-[minmax(0,1fr)_26rem]')).toBe(
    true,
  );
  expect(page.firstElementChild?.classList.contains('2xl:grid-cols-[minmax(0,1fr)_28rem]')).toBe(
    true,
  );
  expect(page.firstElementChild?.firstElementChild?.classList.contains('rounded-none')).toBe(true);
  expect(card?.classList.contains('!rounded-none')).toBe(true);
  await vi.waitFor(() => {
    expect(
      [...page.querySelectorAll('[role="progressbar"]')].map((bar) =>
        bar.getAttribute('aria-label'),
      ),
    ).toEqual(['AC 占比', 'WA 占比', 'TLE 占比', 'MLE 占比', 'RE 占比', 'CE 占比']);
  });
  current.value = { ...problem, creator_nickname: ' ' };
  await nextTick();
  expect(page.querySelector('dl dd')?.textContent?.trim()).toBe('author');
  current.value = { ...problem, creator_nickname: '', creator_username: '' };
  await nextTick();
  expect(page.querySelector('dl dd')?.textContent?.trim()).toBe('—');
});

it('polls only while visible and discards responses from older requests or problem scopes', async () => {
  vi.useFakeTimers();
  const first = deferredResponse();
  const beforeClose = deferredResponse();
  const oldPractice = deferredResponse();
  fetchStatistics
    .mockReturnValueOnce(first.promise)
    .mockResolvedValueOnce(response(counts(9, 3)))
    .mockReturnValueOnce(beforeClose.promise)
    .mockReturnValueOnce(oldPractice.promise)
    .mockResolvedValueOnce(response(counts(10, 2)))
    .mockResolvedValueOnce(response([counts(9, 5), counts(10, 4)]))
    .mockRejectedValue(new Error('offline'));

  const { page, current, contestId, toast } = mountStatement();
  const urls = () => fetchStatistics.mock.calls.map(([request]) => new URL(request.url).pathname);
  expect(urls()).toEqual(['/api/problems/9/statistics']);
  await vi.advanceTimersByTimeAsync(29_999);
  expect(urls()).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(1);
  expect(acPercent(page)).toBe('30.00%');
  first.release(response(counts(9, 1)));
  await vi.advanceTimersByTimeAsync(0);
  expect(acPercent(page)).toBe('30.00%');

  await vi.advanceTimersByTimeAsync(30_000);
  page.querySelector<HTMLButtonElement>('[aria-label="隐藏统计"]')?.click();
  beforeClose.release(response(counts(9, 5)));
  await vi.advanceTimersByTimeAsync(60_000);
  expect(page.querySelector('section[aria-label="提交统计"]')).toBeNull();
  expect(urls()).toHaveLength(3);
  expect(vi.getTimerCount()).toBe(0);

  const reopen = [...page.querySelectorAll('button')].find(
    (button) => button.textContent === '显示提交统计',
  );
  expect(reopen).toBeDefined();
  expect(document.activeElement).toBe(reopen);
  reopen?.click();
  await nextTick();
  await nextTick();
  expect(document.activeElement?.getAttribute('aria-label')).toBe('隐藏统计');
  expect(urls()[3]).toBe('/api/problems/9/statistics');
  expect(acPercent(page)).toBeUndefined();
  current.value = { ...problem, id: 10 };
  await vi.advanceTimersByTimeAsync(0);
  expect(urls()[4]).toBe('/api/problems/10/statistics');
  expect(acPercent(page)).toBe('20.00%');
  oldPractice.release(response(counts(9, 5)));
  await vi.advanceTimersByTimeAsync(0);
  expect(acPercent(page)).toBe('20.00%');

  contestId.value = 7;
  await vi.advanceTimersByTimeAsync(0);
  expect(page.textContent).not.toContain('栈限制');
  expect(urls()[5]).toBe('/api/contests/7/problems/statistics');
  expect(acPercent(page)).toBe('40.00%');
  await vi.advanceTimersByTimeAsync(60_000);
  expect(urls().slice(6)).toEqual(Array(2).fill('/api/contests/7/problems/statistics'));
  expect(toast).not.toHaveBeenCalled();
  expect(acPercent(page)).toBe('40.00%');
  unmount();
  await vi.advanceTimersByTimeAsync(60_000);
  expect(urls()).toHaveLength(8);
  expect(vi.getTimerCount()).toBe(0);
});
