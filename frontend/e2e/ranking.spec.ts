import { expect, test, type Page, type Route } from '@playwright/test';

test.use({ timezoneId: 'Asia/Shanghai' });

const pageOneItems = [
  {
    rank: 1,
    id: 101,
    nickname: '陈墨白',
    avatar_url: null,
    solved_count: 216,
    submission_count: 301,
    ac_count: 216,
    last_solved_at: '2026-12-25T03:40:00Z',
  },
  {
    rank: 2,
    id: 102,
    nickname: '林知秋',
    avatar_url: null,
    solved_count: 184,
    submission_count: 286,
    ac_count: 184,
    last_solved_at: '2026-12-24T13:18:00Z',
  },
  {
    rank: 3,
    id: 103,
    nickname: '苏念安',
    avatar_url: null,
    solved_count: 172,
    submission_count: 294,
    ac_count: 172,
    last_solved_at: '2026-12-24T10:05:00Z',
  },
  {
    rank: 4,
    id: 7,
    nickname: '周景行',
    avatar_url: null,
    solved_count: 159,
    submission_count: 265,
    ac_count: 159,
    last_solved_at: '2026-12-25T01:12:00Z',
  },
  {
    rank: 5,
    id: 105,
    nickname: '许清欢',
    avatar_url: null,
    solved_count: 146,
    submission_count: 280,
    ac_count: 146,
    last_solved_at: '2026-12-23T14:30:00Z',
  },
  {
    rank: 6,
    id: 106,
    nickname: '陆星河',
    avatar_url: null,
    solved_count: 132,
    submission_count: 254,
    ac_count: 132,
    last_solved_at: '2026-12-22T08:45:00Z',
  },
  {
    rank: 7,
    id: 107,
    nickname: '顾长风',
    avatar_url: null,
    solved_count: 118,
    submission_count: 240,
    ac_count: 118,
    last_solved_at: null,
  },
];

function reply(route: Route, data: unknown, status = 200, code = 'OK') {
  return route.fulfill({ status, json: { code, message: code, trace_id: 'e2e-ranking', data } });
}

async function mockRankingEnv(page: Page) {
  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    (route) => {
      const url = new URL(route.request().url());
      switch (url.pathname) {
        case '/api/users/me':
          return reply(route, {
            id: 7,
            username: 'hidden_user_name',
            nickname: '周景行',
            roles: [],
            password_initialized: true,
            perms: [],
          });
        case '/api/users/7':
          return reply(route, {
            id: 7,
            username: 'hidden_user_name',
            nickname: '周景行',
            avatar_url: null,
            email: null,
            profile: {},
            roles: [],
            stats: {
              rank: 4,
              solved_count: 159,
              submission_count: 265,
              ac_count: 159,
              last_solved_at: '2026-12-25T01:12:00Z',
            },
            created_at: '2026-01-01T00:00:00Z',
          });
        case '/api/site/presentation':
          return reply(route, {
            site_name: 'Rhenium',
            subtitle: '',
            footer: '',
            banners: [],
          });
        case '/api/users/rank': {
          const pageNum = Number(url.searchParams.get('page') ?? 1);
          const items =
            pageNum === 1
              ? pageOneItems
              : [
                  {
                    rank: 21,
                    id: 121,
                    nickname: '沈清辞',
                    avatar_url: null,
                    solved_count: 85,
                    submission_count: 176,
                    ac_count: 85,
                    last_solved_at: '2026-12-23T11:02:00Z',
                  },
                ];
          return reply(route, { items, page: pageNum, page_size: 20, total: 42 });
        }
        default:
          return reply(route, null, 404, 'NOT_FOUND');
      }
    },
  );
}

for (const width of [1440, 768, 390]) {
  for (const theme of ['light', 'dark']) {
    test(`ranking page fits ${width}px in ${theme} mode with self-highlight and pagination`, async ({
      page,
    }, testInfo) => {
      await page.setViewportSize({ width, height: 900 });
      if (theme === 'dark') {
        await page.addInitScript(() => {
          if (document.documentElement) document.documentElement.classList.add('app-dark');
          else
            document.addEventListener(
              'DOMContentLoaded',
              () => document.documentElement.classList.add('app-dark'),
              { once: true },
            );
        });
      }
      await mockRankingEnv(page);
      await page.goto('/ranking');

      const table = page.getByRole('table');
      await expect(page.getByRole('heading', { name: '用户排行榜' })).toBeVisible();
      await expect(table.getByText('陈墨白')).toBeVisible();
      await expect(table.getByText('周景行')).toBeVisible();
      await expect(table.getByText('我', { exact: true })).toBeVisible();
      await expect(page.getByRole('heading', { name: '我的排名' })).toBeVisible();
      await expect(page.getByRole('button', { name: '定位我' })).toBeVisible();
      await expect(page.locator('#nprogress')).toHaveCount(0);
      await expect(page.locator('section')).not.toContainText(/hidden_user_name|@|管理员/);

      const noHorizontalOverflow = await page.evaluate(
        () => document.documentElement.scrollWidth <= window.innerWidth,
      );
      expect(noHorizontalOverflow).toBe(true);

      await page.screenshot({
        path: testInfo.outputPath(`ranking-${width}-${theme}-full.png`),
        animations: 'disabled',
        fullPage: true,
      });

      await page.getByRole('button', { name: 'Next Page' }).click();
      await expect(page).toHaveURL('/ranking?page=2');
      await expect(table.getByText('沈清辞')).toBeVisible();
    });
  }
}
