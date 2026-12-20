import { expect, test, type Page, type Route } from '@playwright/test';
import type { components } from '../src/api/generated/schema';

const actor = {
  id: 7,
  username: 'editor',
  nickname: '题目管理员',
  roles: [{ code: 'problem_editor', name: '题目管理员' }],
  password_initialized: true,
};
const tag = { id: 3, name: '动态规划', color: '#6366f1', description: '方法', is_enabled: true };
const language = { id: 2, name: 'C++ 17', description: 'C++', is_spj: true, sort_order: 0 };
const row = {
  id: 18,
  title: '序列求和',
  display_id: 'P1018',
  time_limit_ms: 1000,
  memory_limit_mb: 512,
  tags: [tag],
  ac_count: 0,
  submission_count: 0,
  visibility: 2,
  judge_mode: 'default',
  judge_version: 1,
};
const detail = {
  ...row,
  description: '# 题面',
  input_desc: '输入',
  output_desc: '输出',
  hint: '提示',
  stack_limit_mb: 256,
  code_share: false,
  open_case_result: true,
  remove_end_blank: true,
  judge_case_mode: 'fail_fast',
  examples: [{ input: '1 2', output: '3' }],
  languages: [language],
  created_by: 7,
  updated_by: 7,
  language_ids: [2],
  testcase_count: 2,
} satisfies components['schemas']['AdminProblemDetailDto'];
const cases = [1, 2].map((id) => ({
  id,
  problem_id: 18,
  input_file: `${id}.in`,
  output_file: `${id}.out`,
  sort_order: id,
  is_enabled: true,
  created_at: '2026-12-18T08:00:00Z',
  updated_at: '2026-12-18T08:00:00Z',
  input_size_bytes: 70000,
  output_size_bytes: 1,
}));

async function reply(route: Route, data: unknown, status = 200, code = 'OK') {
  await route.fulfill({ status, json: { code, message: code, trace_id: 'test', data } });
}
async function session(page: Page, perms: string[]) {
  await page.route('**/api/users/me', (route) => reply(route, { ...actor, perms }));
}
async function problemLookups(page: Page) {
  await page.route('**/api/tags**', (route) => reply(route, [tag]));
  await page.route('**/api/languages', (route) => reply(route, [language]));
}

test('classic problem navigation, filters and confirmed visibility use the reviewed contracts', async ({
  page,
}) => {
  await session(page, ['problem:view:all', 'problem:update']);
  await problemLookups(page);
  let visibility = 2;
  await page.route('**/api/admin/problems?*', (route) =>
    reply(route, {
      items: [{ ...row, visibility }],
      page: 1,
      page_size: 10,
      total: 11,
    }),
  );
  await page.route('**/api/admin/problems/18', async (route) => {
    if (route.request().method() === 'GET') return reply(route, { ...detail, visibility });
    visibility = route.request().postDataJSON().visibility;
    return reply(route, { ...row, visibility });
  });
  await page.goto('/');
  const entry = page.getByRole('menubar').getByRole('link', { name: '管理' });
  await expect(entry).toHaveAttribute('href', '/admin/problems');
  await entry.click();
  const group = page.locator('aside').getByRole('button', { name: '题目管理' });
  await group.press('Enter');
  await expect(page.locator('aside').getByRole('link', { name: '题目列表' })).toHaveClass(
    /active-route/,
  );
  await group.press('Space');
  await expect(page.locator('aside').getByRole('link', { name: '题目列表' })).toBeHidden();

  const filtered = page.waitForRequest((request) =>
    new URL(request.url()).searchParams.has('created_by'),
  );
  await page.getByRole('switch', { name: '只显示自己创建的题目' }).click();
  expect(new URL((await filtered).url()).searchParams.get('created_by')).toBe('7');
  await expect(page.locator('main th')).toHaveText([
    'ID',
    '展示ID',
    '标题',
    '创建者',
    '创建时间',
    '最近修改者',
    '修改时间',
    '状态',
    '操作',
  ]);
  await page.getByRole('combobox', { name: '修改题目可见性' }).click();
  await page.getByRole('option', { name: '公开题目' }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: '取消' }).click();
  await expect(page.getByRole('combobox', { name: '修改题目可见性' })).toContainText('隐藏题目');

  await page.getByRole('combobox', { name: '修改题目可见性' }).click();
  await page.getByRole('option', { name: '公开题目' }).click();
  const write = page.waitForRequest(
    (request) => request.method() === 'PUT' && request.url().endsWith('/18'),
  );
  await page.getByRole('alertdialog').getByRole('button', { name: '确认', exact: true }).click();
  expect((await write).postDataJSON()).toMatchObject({
    visibility: 1,
    title: detail.title,
    language_ids: [2],
    tag_ids: [3],
    examples: detail.examples,
    judge_case_mode: 'fail_fast',
    code_share: false,
    stack_limit_mb: 256,
  });
  await expect(page.getByRole('combobox', { name: '修改题目可见性' })).toContainText('公开题目');
  await page.getByRole('link', { name: '编辑题目' }).click();
  await expect(page).toHaveURL('/admin/problems/18/edit');
  await expect(page.locator('aside').getByRole('link', { name: '题目列表' })).toHaveClass(
    /active-route/,
  );
  await expect(page.locator('.p-breadcrumb')).toContainText('题目编辑');
});

test('the mounted editor can author and compile a checker with the selected language', async ({
  page,
}) => {
  await session(page, ['problem:create', 'problem:update', 'problem:view:all']);
  await problemLookups(page);
  await page.route('**/api/admin/problems/compile-spj', (route) => reply(route, { ok: true }));
  await page.route('**/api/admin/problems?*', (route) =>
    reply(route, { items: [row], page: 1, page_size: 10, total: 1 }),
  );
  await page.route('**/api/admin/problems', (route) => reply(route, row, 201));
  await page.goto('/admin/problems/new');
  await expect(page.locator('.md-editor')).toHaveCount(4);
  await page.getByPlaceholder('题目标题').fill('序列求和');
  await page.getByPlaceholder('展示 ID').fill('P1018');
  await expect(page.getByRole('checkbox', { name: 'C++ 17' })).toBeChecked();
  await page.getByRole('button', { name: '高级设置' }).click();
  await page.getByText('特殊判题', { exact: true }).click();
  await page.getByRole('button', { name: '添加/编辑特殊判题代码' }).click();
  const dialog = page.getByRole('dialog');
  const source = 'int main() { return 0; }';
  await dialog.locator('.cm-content').fill(source);
  await dialog.getByRole('combobox', { name: '编译语言' }).click();
  await page.getByRole('option', { name: 'C++ 17' }).click();
  const compile = page.waitForRequest((request) => request.url().endsWith('/compile-spj'));
  await dialog.getByRole('button', { name: '编译', exact: true }).click();
  expect((await compile).postDataJSON()).toEqual({ code: source, language: 'C++ 17' });
  await expect(dialog.getByRole('status').filter({ hasText: '编译成功' })).toBeVisible();
  await dialog.getByRole('button', { name: '确认' }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.locator('main').getByText('编译成功', { exact: true })).toBeVisible();
  const save = page.waitForRequest(
    (request) => request.method() === 'POST' && request.url().endsWith('/api/admin/problems'),
  );
  await page.getByRole('button', { name: '保存', exact: true }).click();
  expect((await save).postDataJSON()).toMatchObject({
    title: detail.title,
    display_id: 'P1018',
    language_ids: [2],
    judge_mode: 'spj',
    spj_code: source,
    spj_language: 'C++ 17',
  });
  await expect(page).toHaveURL('/admin/problems');
});

test('testcase preview omits untouched text and bulk deletion reports failures', async ({
  page,
}) => {
  await session(page, ['problem:testcase:manage']);
  let current = [...cases];
  await page.route('**/api/admin/problems/18/testcases', (route) => reply(route, current));
  await page.route('**/api/admin/problems/18/testcases/1', (route) => {
    if (route.request().method() === 'PUT') return reply(route, cases[0]);
    if (route.request().method() === 'DELETE') {
      current = current.filter((item) => item.id !== 1);
      return reply(route, null);
    }
    return reply(route, {
      id: 1,
      input_content: '预览',
      output_content: '3',
      input_truncated: true,
      output_truncated: false,
      input_size_bytes: 70000,
      output_size_bytes: 1,
    });
  });
  await page.route('**/api/admin/problems/18/testcases/export', (route) =>
    route.fulfill({ contentType: 'application/zip', body: 'archive fixture' }),
  );
  await page.route('**/api/admin/problems/18/testcases/1/download?side=in', (route) =>
    route.fulfill({ contentType: 'application/octet-stream', body: 'file fixture' }),
  );
  await page.route('**/api/admin/problems/18/testcases/2', (route) =>
    reply(route, null, 403, 'PERM_FORBIDDEN'),
  );
  await page.goto('/admin/problems/18/testcases');
  const exportFile = page.waitForEvent('download');
  await page.getByRole('button', { name: '导出 ZIP' }).click();
  expect((await exportFile).suggestedFilename()).toBe('problem-18-testcases.zip');
  await page.getByRole('button', { name: '编辑测试点', exact: true }).first().click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByPlaceholder('输入文件')).toHaveAttribute('readonly', '');
  await expect(dialog.getByPlaceholder('输入文件')).toHaveValue('预览');
  const inputFile = page.waitForEvent('download');
  await dialog.getByRole('button', { name: '下载输入' }).click();
  expect((await inputFile).suggestedFilename()).toBe('1.in');
  await dialog.getByPlaceholder('输出文件').fill('4');
  const save = page.waitForRequest((request) => request.method() === 'PUT');
  await dialog.getByRole('button', { name: '保存' }).click();
  expect((await save).postDataJSON()).toEqual({ output_content: '4' });
  await expect(dialog).toBeHidden();
  await page.getByRole('button', { name: '全选', exact: true }).click();
  await page.getByRole('button', { name: '删除', exact: true }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: '删除', exact: true }).click();
  await expect(page.getByRole('status')).toContainText('已删除 1 项，失败或未确认 1 项');
  await expect(page.getByText('1.in', { exact: true })).toHaveCount(0);
  await expect(page.locator('tr.p-datatable-row-selected')).toContainText('2.in');
});

test('testcase upload distinguishes pair creation, ZIP replacement and side replacement', async ({
  page,
}) => {
  await session(page, ['problem:testcase:manage']);
  await page.route('**/api/admin/problems/18/testcases', (route) =>
    route.request().method() === 'POST' ? reply(route, cases[0], 201) : reply(route, cases),
  );
  await page.route('**/api/admin/problems/18/testcases/upload?*', (route) => reply(route, cases));
  await page.route('**/api/admin/problems/18/testcases/1/files', (route) => reply(route, cases[0]));
  await page.goto('/admin/problems/18/testcases');
  await page.getByRole('button', { name: '上传测试点', exact: true }).click();
  let dialog = page.getByRole('dialog', { name: '上传文件' });
  await dialog.locator('input[type=file]').setInputFiles([
    { name: '3.in', mimeType: 'text/plain', buffer: Buffer.from('1 2') },
    { name: '3.out', mimeType: 'text/plain', buffer: Buffer.from('3') },
  ]);
  const pair = page.waitForRequest(
    (request) => request.method() === 'POST' && request.url().endsWith('/testcases'),
  );
  await dialog.getByRole('button', { name: '上传文件', exact: true }).click();
  expect((await pair).postDataJSON()).toMatchObject({
    input_file: '3.in',
    output_file: '3.out',
    input_content: '1 2',
    output_content: '3',
  });
  await expect(dialog.getByText('已上传文件', { exact: true })).toBeVisible();
  await dialog.press('Escape');
  await page.getByRole('button', { name: '上传压缩包', exact: true }).click();
  dialog = page.getByRole('dialog', { name: '上传文件' });
  await expect(dialog.getByRole('combobox', { name: 'ZIP 导入模式' })).toContainText('追加');
  await dialog.getByRole('combobox', { name: 'ZIP 导入模式' }).click();
  await page.getByRole('option', { name: '替换', exact: true }).click();
  await dialog.locator('input[type=file]').setInputFiles({
    name: 'cases.zip',
    mimeType: 'application/zip',
    buffer: Buffer.from('ZIP fixture'),
  });
  await dialog.getByRole('button', { name: '上传文件', exact: true }).click();
  const zip = page.waitForRequest(
    (request) => request.method() === 'POST' && request.url().includes('mode=replace'),
  );
  await page
    .getByRole('dialog', { name: '确认替换测试点' })
    .getByRole('button', { name: '替换' })
    .click();
  expect((await zip).headers()['content-type']).toContain('multipart/form-data');
  await expect(dialog.getByText('已上传文件', { exact: true })).toBeVisible();
  await dialog.press('Escape');
  await page.getByRole('button', { name: '替换文件' }).first().click();
  const replacement = page.getByRole('dialog', { name: '替换测试点文件' });
  await replacement
    .getByLabel('输入文件')
    .setInputFiles({ name: '1.in', mimeType: 'text/plain', buffer: Buffer.from('1 2') });
  const replacementWrite = page.waitForRequest(
    (request) => request.method() === 'PUT' && request.url().endsWith('/1/files'),
  );
  await replacement.getByRole('button', { name: '确认' }).click();
  expect((await replacementWrite).postData()).toContain('name="input_file"');
});

test('tags preserve the palette and submit enabled and description by keyboard', async ({
  page,
}) => {
  await session(page, ['tag:manage']);
  await page.route('**/api/admin/tags', (route) => reply(route, [tag]));
  await page.route('**/api/admin/tags/3', (route) => reply(route, tag));
  await page.goto('/admin/tags');
  await page.getByRole('button', { name: '编辑 动态规划' }).press('Enter');
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: '#8b5cf6' }).press('Space');
  await dialog.getByLabel('标签描述').fill('常用方法');
  await dialog.getByRole('switch', { name: '启用' }).click();
  const write = page.waitForRequest(
    (request) => request.method() === 'PUT' && request.url().endsWith('/tags/3'),
  );
  await dialog.getByRole('button', { name: '保存' }).click();
  expect((await write).postDataJSON()).toEqual({
    name: tag.name,
    description: '常用方法',
    is_enabled: false,
    color: '#8b5cf6',
  });
});

test('rejudge requires confirmation for four scopes and reports dispatch failures', async ({
  page,
}) => {
  await session(page, ['judge:rejudge', 'contest:update:all']);
  await page.route('**/api/admin/contests?*', (route) =>
    reply(route, {
      items: [{ id: 10, title: '竞赛', can_edit_core: true }],
      total: 1,
      page: 1,
      page_size: 50,
    }),
  );
  await page.route('**/api/admin/contests/10', (route) =>
    reply(route, {
      id: 10,
      title: '竞赛',
      problems: [{ problem_id: 18, display_seq: 1 }],
    }),
  );
  await page.route('**/api/contests/10/problems', (route) =>
    reply(route, [{ problem_id: 18, title: detail.title, display_seq: 1 }]),
  );
  await page.route('**/api/admin/rejudge', (route) =>
    reply(route, { total_count: 8, failed_count: 2 }),
  );
  await page.goto('/admin/rejudge');

  async function dispatch(
    button: ReturnType<Page['getByRole']>,
    expected: components['schemas']['RejudgeScope'],
  ) {
    await button.click();
    const request = page.waitForRequest(
      (request) => request.method() === 'POST' && request.url().endsWith('/rejudge'),
    );
    await page.getByRole('alertdialog').getByRole('button', { name: '重判', exact: true }).click();
    expect((await request).postDataJSON()).toEqual(expected);
    await expect(page.getByRole('status')).toContainText('影响提交 8 条，派发失败 2 条');
  }

  await page.getByRole('combobox', { name: '整场比赛' }).click();
  await page.getByRole('option', { name: /竞赛/ }).click();
  await dispatch(page.getByRole('button', { name: '开始比赛重判' }), {
    scope: 'contest',
    contest_id: 10,
  });
  await page.getByRole('combobox', { name: '赛题所在比赛' }).click();
  await page.getByRole('option', { name: /竞赛/ }).click();
  await page.getByRole('combobox', { name: '比赛题目' }).click();
  await page.getByRole('option', { name: detail.title }).click();
  await dispatch(page.getByRole('button', { name: '开始题目重判' }).first(), {
    scope: 'contest_problem',
    contest_id: 10,
    problem_id: 18,
  });
  await page.getByRole('textbox', { name: '提交 ID' }).fill('12');
  await dispatch(page.getByRole('button', { name: '开始提交重判' }), {
    scope: 'submission',
    submit_id: 12,
  });
  await page.getByLabel('题目ID').fill('18');
  await dispatch(page.getByRole('button', { name: '开始题目重判' }).last(), {
    scope: 'problem',
    problem_id: 18,
    include_contest: false,
  });
  await page.getByRole('checkbox', { name: '包括竞赛提交' }).check();
  await dispatch(page.getByRole('button', { name: '开始题目重判' }).last(), {
    scope: 'problem',
    problem_id: 18,
    include_contest: true,
  });
});

test('new problem authors keep the old phone editor width and can save without compile permission', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await session(page, ['problem:create']);
  await problemLookups(page);
  await page.route('**/api/admin/problems', (route) => reply(route, row, 201));
  await page.goto('/admin/problems/new');
  const editor = page.locator('.md-editor').first();
  await expect(editor).toBeVisible();
  await expect(page.getByRole('checkbox', { name: 'C++ 17' })).toBeChecked();
  expect(await editor.evaluate((element) => element.getBoundingClientRect().width)).toBeCloseTo(
    287.5,
    0,
  );
  await expect(page.locator('.md-editor [id$="-save"]')).toHaveCount(0);
  await page.getByPlaceholder('题目标题').fill(detail.title);
  await page.getByRole('button', { name: '高级设置' }).click();
  await page.getByText('特殊判题', { exact: true }).click();
  await page.getByRole('button', { name: '添加/编辑特殊判题代码' }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('button', { name: '编译', exact: true })).toHaveCount(0);
  await dialog.locator('.cm-content').fill('int main() { return 0; }');
  await dialog.getByRole('combobox', { name: '编译语言' }).click();
  await page.getByRole('option', { name: 'C++ 17' }).click();
  await dialog.getByRole('button', { name: '确认' }).click();
  const save = page.waitForRequest(
    (request) => request.method() === 'POST' && request.url().endsWith('/api/admin/problems'),
  );
  await page.getByRole('button', { name: '保存', exact: true }).click();
  expect((await save).postDataJSON()).toMatchObject({
    title: detail.title,
    language_ids: [2],
    judge_mode: 'spj',
  });
  await expect(page).toHaveURL('/');
});
