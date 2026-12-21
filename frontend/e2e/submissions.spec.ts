import { expect, test, type Page, type Route } from '@playwright/test';
import { mockOpenFeaturePolicy } from './fixtures/open-policy';

const language = { id: 1, name: 'C++ 17', is_spj: true, sort_order: 1 };
const user = {
  id: 7,
  username: 'alice',
  nickname: 'Alice',
  password_initialized: true,
  perms: [],
  roles: [],
};
const problem = {
  id: 42,
  title: '练习题',
  description: '题面',
  examples: [],
  tags: [],
  languages: [language],
  time_limit_ms: 1000,
  memory_limit_mb: 128,
  submission_count: 4,
  ac_count: 1,
  judge_mode: 'default',
  judge_case_mode: 'fail_fast',
  visibility: 1,
};
const submission = {
  submit_id: 80,
  problem_id: 42,
  problem_title: '练习题',
  user_id: 7,
  username: 'alice',
  language_id: 1,
  status: 0,
  time_ms: 3,
  memory_kb: 125,
  code_bytes: 22,
  created_at: '2026-12-17T19:00:00Z',
};

function ok(route: Route, data: unknown) {
  return route.fulfill({ json: { code: 'OK', message: 'ok', trace_id: 'e2e', data } });
}

async function mockSite(page: Page, authenticated: boolean) {
  let signedIn = authenticated;
  await page.route('**/api/users/me', (route) =>
    signedIn
      ? ok(route, user)
      : route.fulfill({ status: 401, json: { code: 'AUTH_UNAUTHORIZED' } }),
  );
  await page.route('**/api/auth/login', (route) => {
    signedIn = true;
    return ok(route, user);
  });
  await page.route('**/api/auth/logout', (route) => {
    signedIn = false;
    return ok(route, null);
  });
  await page.route('**/api/problems/42', (route) => ok(route, problem));
  await page.route('**/api/languages', (route) => ok(route, [language]));
  await page.route('**/api/users/7', (route) => ok(route, user));
}

async function signIn(page: Page) {
  await expect(page).toHaveURL(/\/login\?redirect=/);
  await page.getByLabel('用户名').fill('alice');
  await page.getByLabel('密码').fill('secret');
  await page.getByRole('button', { name: '登录', exact: true }).click();
}

test('guest login opens the old editor and draft undo survives navigation', async ({ page }) => {
  await mockSite(page, false);
  await page.route('**/api/submissions?**', (route) => ok(route, { items: [], has_more: false }));
  await page.goto('/problems/42');
  await page.getByRole('button', { name: '提交解答' }).press('Enter');
  await signIn(page);
  await expect(page).toHaveURL('/problems/42');
  const dialog = page.getByRole('dialog', { name: '代码提交' });
  await expect(dialog).toBeVisible();
  const editor = dialog.locator('.cm-content');
  await editor.click();
  await page.keyboard.insertText('int main() {}');
  await expect(editor).toHaveText('int main() {}');
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(page.getByRole('button', { name: '提交解答' })).toBeFocused();

  await page.getByRole('button', { name: '提交记录' }).click();
  await expect(page).toHaveURL('/submissions?problem_id=42');
  await page.goBack();
  await page.getByRole('button', { name: '提交解答' }).click();
  await expect(editor).toHaveText('int main() {}');
  await editor.focus();
  await page.keyboard.press('Control+z');
  await expect(editor).toHaveText('');
  await page.keyboard.press('Control+y');
  await expect(editor).toHaveText('int main() {}');

  await page.reload();
  await page.getByRole('button', { name: '提交解答' }).click();
  await expect(editor).toHaveText('');
});

test('submit failures retain code and a progress retry sends no extra POST', async ({ page }) => {
  await mockOpenFeaturePolicy(page);
  await mockSite(page, true);
  let posts = 0;
  let statusReads = 0;
  await page.route('**/api/submissions', async (route) => {
    expect(route.request().method()).toBe('POST');
    expect(route.request().postDataJSON()).toEqual({
      problem_id: 42,
      language_id: 1,
      code: 'int main() {}',
    });
    posts += 1;
    if (posts === 1) return route.abort();
    return ok(route, { submit_id: 80, status: 5 });
  });
  await page.route('**/api/submissions/80/status', (route) => {
    statusReads += 1;
    if (statusReads === 1) return route.abort();
    return ok(route, {
      submit_id: 80,
      status: statusReads === 2 ? 5 : 0,
      queue_ahead: statusReads === 2 ? 0 : null,
      time_ms: 3,
      memory_kb: 125,
      updated_at: 1,
    });
  });
  await page.goto('/problems/42');
  await page.getByRole('button', { name: '提交解答' }).click();
  const editor = page.locator('.cm-content');
  await editor.click();
  await page.keyboard.insertText('int main() {}');
  const submit = page.getByRole('button', { name: '提交代码' });
  await submit.dblclick();
  await expect(page.getByText('暂时无法确认提交结果，请先查看提交记录。')).toBeVisible();
  await expect(editor).toHaveText('int main() {}');
  expect(posts).toBe(1);
  await submit.click();
  await page.getByRole('button', { name: '重试获取状态' }).click();
  await expect(page.getByText('前方还有 0 个待评测提交')).toBeVisible();
  const result = page.getByRole('dialog', { name: '提交状态' });
  await expect(result.getByText('Accepted')).toBeVisible();
  await expect(result.getByText('3ms')).toBeVisible();
  await result.getByRole('button', { name: '返回题目' }).click();
  await expect(result).toBeHidden();
  expect(posts).toBe(2);
  expect(statusReads).toBe(3);
});

test('cursor navigation and the own-record filter use the surviving classic controls', async ({
  page,
}) => {
  await mockSite(page, true);
  const agesInMinutes = [20, 323, 54 * 1440];
  const createdAt = agesInMinutes.map((age) => new Date(Date.now() - age * 60_000).toISOString());
  await page.route('**/api/submissions?**', (route) => {
    const params = new URL(route.request().url()).searchParams;
    if (params.get('mine') === 'true') return ok(route, { items: [submission], has_more: false });
    if (params.has('cursor'))
      return ok(route, { items: [{ ...submission, submit_id: 50 }], has_more: false });
    return ok(route, {
      items: Array.from({ length: 30 }, (_, i) => ({
        ...submission,
        submit_id: 80 - i,
        created_at: createdAt[i % createdAt.length],
      })),
      has_more: true,
      next_cursor: 51,
    });
  });
  await page.goto('/submissions?problem_id=42');
  await expect(page.getByRole('link', { name: '评测' })).toHaveAttribute('aria-current', 'page');
  await expect(page.getByRole('columnheader')).toHaveText([
    'Run ID',
    '题目',
    '状态',
    '运行时间',
    '运行内存',
    '代码长度',
    '语言',
    '用户',
    '提交时间',
  ]);
  await expect(page.getByRole('link', { name: '练习题' }).first()).toBeVisible();
  await expect(page.getByRole('link', { name: 'alice' }).first()).toBeVisible();
  await expect(page.getByText('20分钟前', { exact: true }).first()).toBeVisible();
  await expect(page.getByText('5h前', { exact: true }).first()).toBeVisible();
  await expect(page.getByText('54天前', { exact: true }).first()).toBeVisible();
  await expect(page.getByText('显示 1 到 30 条')).toBeVisible();
  await page.getByRole('button', { name: '下一页' }).press('Enter');
  await expect(page).toHaveURL(/cursor=51/);
  await expect(page.getByText('显示 31 到 31 条')).toBeVisible();
  await page.reload();
  await expect(page.getByText('显示 31 到 31 条')).toBeVisible();
  await page.getByRole('button', { name: '上一页' }).press('Enter');
  await expect(page.getByText('显示 1 到 30 条')).toBeVisible();
  await page.getByRole('switch', { name: '只显示自己' }).press('Space');
  await expect(page).toHaveURL(/mine=true/);
  await expect(page.getByRole('switch', { name: '只显示自己' })).toBeChecked();
  await expect(page.getByRole('link', { name: 'C++ 17' })).toHaveAttribute(
    'href',
    '/submissions/80',
  );
});

test('pending detail refreshes terminal verdict and gates source, cases and diagnostics separately', async ({
  page,
}) => {
  await mockSite(page, false);
  let terminal = false;
  await page.route('**/api/submissions/80', (route) =>
    ok(route, {
      ...submission,
      status: terminal ? -2 : 7,
      can_view_code: true,
      can_view_cases: false,
      can_view_error: false,
      error_message: 'hidden diagnostic',
      code: 'int main() { /* <img src=x> */ }',
      cases: [{ case_id: 1, seq: 1, status: 0, time_ms: 1, memory_kb: 3 }],
    }),
  );
  await page.route('**/api/submissions/80/status', async (route) => {
    terminal = true;
    return ok(route, { submit_id: 80, status: -2, updated_at: 1 });
  });
  await page.goto('/submissions/80');
  await expect(page.getByRole('heading', { name: 'Compile Error' })).toBeVisible();
  await expect(page.locator('pre code')).toHaveText('int main() { /* <img src=x> */ }');
  await expect(page.locator('pre code img')).toHaveCount(0);
  await expect(page.getByText('hidden diagnostic')).toHaveCount(0);
  await expect(page.getByRole('heading', { name: '测试点详情' })).toHaveCount(0);
  await expect(page.getByRole('link', { name: '评测' })).toHaveAttribute('aria-current', 'page');
});

test('owner and guest see only the permitted submission content', async ({ page, context }) => {
  await mockSite(page, true);
  const code = 'int main() { return 0; }';
  const compileFailure = { ...submission, status: -2, error_message: '编译器诊断文本', code };
  const accepted = {
    ...submission,
    status: 0,
    error_message: null,
    code,
    cases: [{ case_id: 6, seq: 0, status: 0, time_ms: 2, memory_kb: 64 }],
  };
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await page.route('**/api/submissions/80', (route) =>
    ok(route, {
      ...compileFailure,
      can_view_error: true,
      can_view_code: true,
      can_view_cases: false,
    }),
  );
  await page.route('**/api/submissions/81', (route) =>
    ok(route, { ...accepted, can_view_error: false, can_view_code: true, can_view_cases: true }),
  );
  await page.goto('/submissions/80');
  await expect(page.getByRole('heading', { name: '编译错误' })).toBeVisible();
  await expect(page.getByText('编译器诊断文本', { exact: true })).toBeVisible();
  await expect(page.getByRole('heading', { name: '代码', exact: true })).toBeVisible();
  await page.locator('.copy-to-clipboard-button').press('Enter');
  await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe(code);
  await page.goto('/submissions/81');
  await expect(page.getByRole('heading', { name: '测试点详情' })).toBeVisible();
  await expect(page.getByText('#1', { exact: true })).toBeVisible();
  await expect(page.getByText('#0', { exact: true })).toHaveCount(0);

  await mockSite(page, false);
  await page.route('**/api/submissions/81', (route) =>
    ok(route, { ...accepted, can_view_error: false, can_view_code: false, can_view_cases: true }),
  );
  await page.reload();
  await expect(page.getByRole('heading', { name: '测试点详情' })).toBeVisible();
  await expect(page.getByRole('heading', { name: '代码', exact: true })).toHaveCount(0);
  await page.route('**/api/submissions/82', (route) =>
    route.fulfill({ status: 403, json: { code: 'PERM_FORBIDDEN' } }),
  );
  await page.goto('/submissions/82');
  await expect(page.getByRole('heading', { name: '访问受限' })).toBeVisible();
  await expect(page.getByRole('link', { name: '返回提交列表' })).toHaveAttribute(
    'href',
    '/submissions',
  );
  await page.getByRole('button', { name: '返回上一级' }).press('Enter');
  await expect(page).toHaveURL('/submissions/81');
});
