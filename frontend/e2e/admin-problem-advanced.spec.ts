import { expect, test, type Page, type Route } from '@playwright/test';
import type { components } from '../src/api/generated/schema';

const language = { id: 2, name: 'C++ 17', is_spj: true, sort_order: 0 };
const problem = {
  id: 18,
  title: '高级设置回填',
  display_id: 'P1018',
  visibility: 2,
  judge_version: 4,
  judge_mode: 'default',
  judge_case_mode: 'all_cases',
  time_limit_ms: 1700,
  memory_limit_mb: 320,
  stack_limit_mb: 256,
  code_share: true,
  remove_end_blank: false,
  open_case_result: false,
  examples: [{ input: '2 3', output: '5' }],
  languages: [language],
  language_ids: [2],
  tags: [],
  testcase_count: 1,
  created_by: 7,
  updated_by: 7,
  ac_count: 0,
  submission_count: 0,
} satisfies components['schemas']['AdminProblemDetailDto'];

function reply(route: Route, data: unknown, status = 200, code = 'OK') {
  return route.fulfill({ status, json: { code, message: code, trace_id: 'advanced', data } });
}

async function setupEditor(page: Page) {
  await page.route('**/api/users/me', (route) =>
    reply(route, {
      id: 7,
      username: 'editor',
      nickname: '题目编辑者',
      roles: [],
      perms: ['problem:create', 'problem:update', 'problem:view:all'],
      password_initialized: true,
    }),
  );
  await page.route('**/api/languages', (route) => reply(route, [language]));
  await page.route('**/api/tags**', (route) => reply(route, []));
  await page.route('**/api/admin/problems?*', (route) =>
    reply(route, { items: [], page: 1, page_size: 10, total: 0 }),
  );
}

test('new problems can submit the existing advanced defaults while collapsed', async ({ page }) => {
  await setupEditor(page);
  await page.route('**/api/admin/problems', (route) => reply(route, problem, 201));
  await page.goto('/admin/problems/new');
  const advanced = page.getByRole('button', { name: '高级设置' });
  await expect(advanced).toHaveAttribute('aria-expanded', 'false');
  await expect(page.getByRole('spinbutton', { name: '栈限制(MiB)' })).toBeHidden();
  await expect(page.getByRole('checkbox', { name: language.name })).toBeChecked();
  await page.getByPlaceholder('题目标题').fill('默认高级设置');
  const saved = page.waitForRequest(
    (request) => request.url().endsWith('/api/admin/problems') && request.method() === 'POST',
  );
  await page.getByRole('button', { name: '保存', exact: true }).click();
  expect((await saved).postDataJSON()).toMatchObject({
    title: '默认高级设置',
    language_ids: [2],
    code_share: false,
    stack_limit_mb: 512,
    judge_mode: 'default',
    judge_case_mode: 'fail_fast',
    remove_end_blank: true,
    open_case_result: true,
    spj_code: '',
    spj_language: '',
  });
  await expect(page).toHaveURL('/admin/problems');
});

test('editing hydrates advanced controls and preserves changes on a collapsed save', async ({
  page,
}) => {
  await setupEditor(page);
  await page.route('**/api/admin/problems/18', (route) => reply(route, problem));
  await page.goto('/admin/problems/18/edit');
  await expect(page.getByPlaceholder('题目标题')).toHaveValue(problem.title);
  const advanced = page.getByRole('button', { name: '高级设置' });
  const stack = page.getByRole('spinbutton', { name: '栈限制(MiB)' });
  const sharing = page.getByRole('switch', { name: '代码是否可分享' });
  await expect(advanced).toHaveAttribute('aria-expanded', 'false');
  await advanced.press('Enter');
  await expect(advanced).toHaveAttribute('aria-expanded', 'true');
  await expect(stack).toHaveValue('256MiB');
  await expect(sharing).toBeChecked();
  await expect(page.getByRole('radio', { name: '全部评测' })).toBeChecked();
  await expect(
    page.getByRole('switch', { name: '自动移除输出数据行末的无效空格' }),
  ).not.toBeChecked();
  await expect(page.getByRole('switch', { name: '允许查看评测点测评结果' })).not.toBeChecked();
  await stack.fill('384');
  await stack.press('Tab');
  await sharing.click();
  await advanced.press('Space');
  await expect(stack).toBeHidden();
  await advanced.click();
  await expect(stack).toHaveValue('384MiB');
  await expect(sharing).not.toBeChecked();
  await advanced.click();

  const saved = page.waitForRequest(
    (request) => request.url().endsWith('/api/admin/problems/18') && request.method() === 'PUT',
  );
  await page.getByRole('button', { name: '保存', exact: true }).click();
  expect((await saved).postDataJSON()).toMatchObject({
    title: problem.title,
    time_limit_ms: 1700,
    memory_limit_mb: 320,
    stack_limit_mb: 384,
    code_share: false,
    judge_mode: 'default',
    judge_case_mode: 'all_cases',
    remove_end_blank: false,
    open_case_result: false,
    examples: problem.examples,
    language_ids: [2],
  });
  await expect(page).toHaveURL('/admin/problems');
});

test('save opens collapsed settings and focuses the invalid stack or checker action', async ({
  page,
}) => {
  await setupEditor(page);
  let writes = 0;
  await page.route('**/api/admin/problems', (route) => {
    if (route.request().method() === 'POST') writes += 1;
    return reply(route, problem, 201);
  });
  await page.goto('/admin/problems/new');
  await expect(page.getByRole('checkbox', { name: language.name })).toBeChecked();
  await page.getByPlaceholder('题目标题').fill('保留未完成的草稿');
  const advanced = page.getByRole('button', { name: '高级设置' });
  const stack = page.getByRole('spinbutton', { name: '栈限制(MiB)' });
  const save = page.getByRole('button', { name: '保存', exact: true });
  await advanced.click();
  await stack.fill('8');
  await stack.press('Tab');
  await advanced.click();
  await save.click();
  await expect(advanced).toHaveAttribute('aria-expanded', 'true');
  await expect(stack).toBeFocused();
  await expect(page.getByRole('alert').filter({ hasText: /16.*2048/ })).toBeVisible();
  await expect(stack).toHaveValue('8MiB');
  expect(writes).toBe(0);

  await stack.fill('256');
  await stack.press('Tab');
  await page.getByRole('radio', { name: '特殊判题' }).check();
  const checker = page.getByRole('button', { name: '添加/编辑特殊判题代码' });
  await advanced.click();
  await save.click();
  await expect(advanced).toHaveAttribute('aria-expanded', 'true');
  await expect(checker).toBeFocused();
  await expect(page.getByRole('alert').filter({ hasText: /判题代码.*编译语言/ })).toBeVisible();
  await expect(page.getByPlaceholder('题目标题')).toHaveValue('保留未完成的草稿');
  expect(writes).toBe(0);
});

test('a rejected edit keeps the hydrated checker and draft available for retry', async ({
  page,
}) => {
  await setupEditor(page);
  const detail = {
    ...problem,
    judge_mode: 'interactive',
    spj_code: 'int main() { return 0; }',
    spj_language: language.name,
  };
  let writes = 0;
  await page.route('**/api/admin/problems/18', (route) => {
    if (route.request().method() === 'GET') return reply(route, detail);
    writes += 1;
    return writes === 1 ? reply(route, null, 400, 'VALIDATION_FAILED') : reply(route, detail);
  });
  await page.goto('/admin/problems/18/edit');
  const title = page.getByPlaceholder('题目标题');
  await expect(title).toHaveValue(problem.title);
  await title.fill('编辑后的题目');
  const advanced = page.getByRole('button', { name: '高级设置' });
  await expect(advanced).toHaveAttribute('aria-expanded', 'false');
  const save = page.getByRole('button', { name: '保存', exact: true });
  await save.click();
  await expect(page.getByRole('alert').filter({ hasText: '输入未通过服务端校验' })).toBeVisible();
  await expect(title).toHaveValue('编辑后的题目');
  await expect(advanced).toHaveAttribute('aria-expanded', 'false');
  await advanced.click();
  await expect(page.getByRole('radio', { name: '交互判题' })).toBeChecked();
  await page.getByRole('button', { name: '添加/编辑交互判题代码' }).click();
  const dialog = page.getByRole('dialog', { name: '编辑交互判题代码' });
  await expect(dialog.locator('.cm-content')).toHaveText(detail.spj_code);
  await expect(dialog.getByRole('combobox', { name: '编译语言' })).toContainText(language.name);
  await dialog.getByRole('button', { name: '确认' }).click();
  await expect(dialog).toHaveCount(0);
  await advanced.click();

  const retried = page.waitForRequest(
    (request) => request.url().endsWith('/api/admin/problems/18') && request.method() === 'PUT',
  );
  await save.click();
  expect((await retried).postDataJSON()).toMatchObject({
    title: '编辑后的题目',
    judge_mode: 'interactive',
    spj_code: detail.spj_code,
    spj_language: language.name,
    judge_case_mode: 'all_cases',
  });
  await expect(page).toHaveURL('/admin/problems');
  expect(writes).toBe(2);
});
