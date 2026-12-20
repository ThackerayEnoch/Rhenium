import { expect, test, type Route } from '@playwright/test';
import type { components } from '../src/api/generated/schema';

const row = {
  id: 30,
  display_id: 'ZA',
  title: '当前题目',
  visibility: 1,
  judge_mode: 'default',
  judge_version: 1,
  time_limit_ms: 1000,
  memory_limit_mb: 512,
  submission_count: 0,
  ac_count: 0,
  is_solved: false,
  wa_count: 0,
  tle_count: 0,
  mle_count: 0,
  re_count: 0,
  ce_count: 0,
  tags: [],
} satisfies components['schemas']['ProblemListItemDto'];

function reply(route: Route, data: unknown) {
  return route.fulfill({ json: { code: 'OK', message: 'OK', trace_id: 'catalog', data } });
}

test.use({ timezoneId: 'Asia/Shanghai' });

test('server pages display audit metadata, fallbacks and blue problem links', async ({ page }) => {
  await page.route('**/api/users/me', (route) =>
    reply(route, {
      id: 7,
      username: 'editor',
      nickname: '题目管理员',
      roles: [],
      perms: ['problem:view:all'],
      password_initialized: true,
    }),
  );
  await page.route('**/api/tags**', (route) => reply(route, []));
  await page.route('**/api/admin/problems?*', (route) => {
    const pageNumber = Number(new URL(route.request().url()).searchParams.get('page'));
    const items =
      pageNumber === 1
        ? [
            {
              ...row,
              created_by_nickname: '创建人昵称',
              updated_by_nickname: '编辑人昵称',
              created_at: '2026-12-18T08:00:00Z',
              updated_at: '2026-12-19T09:10:11Z',
            },
            {
              ...row,
              id: 29,
              title: '没有可用审计数据',
              created_by_nickname: null,
              updated_by_nickname: '  ',
              created_at: 'invalid',
              updated_at: null,
            },
          ]
        : [{ ...row, id: 10, title: '旧版条目' }];
    return reply(route, { items, page: pageNumber, page_size: 10, total: 11 });
  });
  await page.route('**/api/problems/30', (route) =>
    reply(route, {
      ...row,
      stack_limit_mb: 128,
      examples: [],
      languages: [],
      remove_end_blank: true,
      open_case_result: false,
      code_share: false,
    }),
  );

  await page.goto('/admin/problems');
  const listed = page.getByRole('row', { name: /当前题目/ });
  await expect(listed.getByRole('cell', { name: '创建人昵称' })).toBeVisible();
  await expect(listed.getByRole('cell', { name: '编辑人昵称' })).toBeVisible();
  await expect(listed).toContainText('2026/12/18 16:00:00');
  await expect(listed).toContainText('2026/12/19 17:10:11');
  await expect(
    page.getByRole('row', { name: /没有可用审计数据/ }).getByText('—', { exact: true }),
  ).toHaveCount(4);
  await expect(page.getByRole('main')).toContainText('最后编辑核心配置');
  await expect(page.getByRole('main')).toContainText('题目记录最近更新');

  const more = page.waitForRequest((request) => {
    const url = new URL(request.url());
    return url.pathname === '/api/admin/problems' && url.searchParams.get('page') === '2';
  });
  await page.getByRole('button', { name: /page 2/i }).click();
  expect(new URL((await more).url()).searchParams.get('page_size')).toBe('10');
  await expect(
    page.getByRole('row', { name: /旧版条目/ }).getByText('—', { exact: true }),
  ).toHaveCount(4);
  await page.getByRole('button', { name: /page 1/i }).click();

  const link = page.getByRole('link', { name: '当前题目' });
  await expect(link).toHaveAttribute('href', '/problems/30');
  await expect(link).toHaveClass(/text-blue-/);
  await link.click();
  await expect(page).toHaveURL(/\/problems\/30$/);
  await page.goBack();
  await expect(link).toBeVisible();
  await link.focus();
  await expect(link).toBeFocused();
  await link.press('Enter');
  await expect(page).toHaveURL(/\/problems\/30$/);
});
