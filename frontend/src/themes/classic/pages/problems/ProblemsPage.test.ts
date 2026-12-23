import ToastService from 'primevue/toastservice';
import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, nextTick, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import type { components } from '@/api/generated/schema';
import ProblemsPage from './ProblemsPage.vue';

const fetchResponse = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});

type Problem = components['schemas']['ProblemListItemDto'];
let app: App | undefined;
let root: HTMLElement | undefined;

function problem(id: number, fields: Partial<Problem> = {}): Problem {
  return {
    id,
    title: `题目 ${id}`,
    judge_mode: 'acm',
    judge_version: 1,
    visibility: 1,
    time_limit_ms: 1000,
    memory_limit_mb: 128,
    tags: [],
    is_solved: false,
    submission_count: 0,
    ac_count: 0,
    wa_count: 0,
    tle_count: 0,
    mle_count: 0,
    re_count: 0,
    ce_count: 0,
    ...fields,
  };
}

async function mountProblems(items: Problem[], location = '/problems') {
  fetchResponse.mockImplementation(async (request) => {
    const url = new URL(request.url, 'http://localhost');
    const data =
      url.pathname === '/api/problems'
        ? { items, page: Number(url.searchParams.get('page')), page_size: 30, total: 100 }
        : [{ id: 8, name: 'DP', color: '#334455' }];
    return Response.json({ code: 'OK', message: 'success', trace_id: 'test', data });
  });
  const router = createRouter({
    history: createMemoryHistory(),
    routes: ['/problems', '/problems/:problemId'].map((path) => ({
      path,
      component: ProblemsPage,
    })),
  });
  await router.push(location);
  const container = document.createElement('div');
  root = container;
  document.body.append(container);
  app = createApp(ProblemsPage).use(router).use(ToastService).use(PrimeVue);
  app.mount(container);
  await vi.waitFor(() => expect(container.querySelectorAll('tbody tr')).toHaveLength(items.length));
  return container;
}

afterEach(() => {
  app?.unmount();
  root?.remove();
  fetchResponse.mockReset();
});

afterAll(() => vi.unstubAllGlobals());

it('shows the caller’s verdict tag, leaving null and missing statuses empty', async () => {
  const table = await mountProblems([
    problem(1, { user_status: 'WA' }),
    problem(2, { user_status: 'AC', is_solved: true }),
    problem(3, { user_status: null }),
    problem(4),
  ]);
  const cells = Array.from(table.querySelectorAll('tbody tr td:first-child'));

  expect(cells.map((cell) => cell.querySelector('.p-tag')?.textContent)).toEqual([
    'WA',
    'AC',
    undefined,
    undefined,
  ]);
});

it('toggles a selected tag, preserves the keyword and resets pagination on both clicks', async () => {
  const page = await mountProblems([problem(1)], '/problems?keyword=stack&page=2');
  const tag = () => page.querySelector<HTMLElement>('[aria-pressed]');
  await vi.waitFor(() => {
    expect(tag()?.textContent?.trim()).toBe('DP');
  });
  const latestQuery = () => {
    const request = fetchResponse.mock.calls
      .map(([input]) => new URL(input.url, 'http://localhost'))
      .filter((url) => url.pathname === '/api/problems')
      .at(-1);
    return request && Object.fromEntries(request.searchParams);
  };
  expect(latestQuery()).toMatchObject({ keyword: 'stack', page: '2' });
  tag()?.click();
  await vi.waitFor(() => {
    expect(latestQuery()).toMatchObject({ keyword: 'stack', page: '1', tag_id: '8' });
    expect(tag()?.getAttribute('aria-pressed')).toBe('true');
    expect(tag()?.classList.contains('ring-2')).toBe(true);
  });
  tag()?.click();
  await vi.waitFor(() => {
    expect(latestQuery()).not.toHaveProperty('tag_id');
    expect(latestQuery()).toMatchObject({ keyword: 'stack', page: '1' });
    expect(tag()?.getAttribute('aria-pressed')).toBe('false');
    expect(tag()?.classList.contains('ring-2')).toBe(false);
  });
});

it.each([
  { count: 0, total: 0, width: '0%', text: '0.00%' },
  { count: 1, total: 80, width: '1.25%', text: '1.25%' },
])('uses each verdict color on the $text label without changing fill width', async (scenario) => {
  const { count, total, width, text } = scenario;
  const page = await mountProblems([
    problem(1, {
      submission_count: total,
      ac_count: count,
      wa_count: count,
      tle_count: count,
      mle_count: count,
      re_count: count,
      ce_count: count,
    }),
  ]);
  page.querySelector('tbody a')?.dispatchEvent(new FocusEvent('focus'));
  await nextTick();
  const expected = [
    ['AC', 'bg-[#10b981]', 'text-white'],
    ['WA', 'bg-[#f56c6c]', 'text-white'],
    ['TLE', 'bg-black', 'text-white'],
    ['MLE', 'bg-black', 'text-white'],
    ['RE', 'bg-[#9c3dcd]', 'text-white'],
    ['CE', 'bg-[#eab308]', 'text-gray-900'],
  ];
  for (const [verdict, background, foreground] of expected) {
    const bar = page.querySelector(`[aria-label="${verdict} 占比"]`);
    const label = bar?.parentElement?.querySelector('[aria-hidden="true"] span');
    expect(label?.textContent?.trim()).toBe(text);
    expect(Array.from(label?.classList ?? [])).toEqual(
      expect.arrayContaining([background, foreground]),
    );
    expect(bar?.querySelector<HTMLElement>('.p-progressbar-value')?.style.width).toBe(width);
  }
});

it.each([
  { count: 0, total: 0, width: '0%', text: '0.00%', insideFill: false },
  { count: 0, total: 10, width: '0%', text: '0.00%', insideFill: false },
  { count: 1, total: 80, width: '1.25%', text: '1.25%', insideFill: false },
  { count: 2, total: 10, width: '20%', text: '20.00%', insideFill: true },
  { count: 10, total: 10, width: '100%', text: '100.00%', insideFill: true },
])(
  'shows the exact CE fill and readable label for $count/$total',
  async ({ count, total, width, text, insideFill }) => {
    const page = await mountProblems([problem(1, { ce_count: count, submission_count: total })]);
    page.querySelector('tbody a')?.dispatchEvent(new FocusEvent('focus'));
    await nextTick();
    const sidebar = page.querySelector('[aria-label="题目统计和标签"]');
    expect(sidebar?.querySelector('h2')?.textContent?.trim()).toBe('题目 1');
    const bars = Array.from(sidebar?.querySelectorAll('[role="progressbar"]') ?? []);
    expect(bars.map((bar) => bar.getAttribute('aria-label'))).toEqual([
      'AC 占比',
      'WA 占比',
      'TLE 占比',
      'MLE 占比',
      'RE 占比',
      'CE 占比',
    ]);
    const bar = sidebar?.querySelector<HTMLElement>('[aria-label="CE 占比"]');
    const fill = bar?.querySelector<HTMLElement>('.p-progressbar-value');
    expect(bar?.style.getPropertyValue('--verdict-color')).toBe('#facc15');
    expect(fill?.style.width).toBe(width);
    expect(fill?.textContent?.trim()).toBe(insideFill ? text : '');
    const overlay = bar?.parentElement?.querySelector<HTMLElement>('[aria-hidden="true"]');
    if (insideFill) {
      expect(overlay).toBeNull();
    } else {
      expect(overlay?.textContent?.trim()).toBe(text);
      expect(getComputedStyle(overlay!).pointerEvents).toBe('none');
    }
  },
);
