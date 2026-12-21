import { expect, test, type Page, type Route } from '@playwright/test';
import { utils, write } from 'xlsx';

const time = '2026-12-18T08:00:00Z';
const account = {
  id: 9,
  username: 'alice',
  nickname: 'Alice',
  roles: [{ code: 'user', name: '用户' }],
  is_disabled: false,
  password_initialized: true,
  profile: {},
  created_at: time,
  updated_at: time,
  last_login_at: time,
};
const permissions = [
  { id: 12, name: '查看用户', code: 'user:view:all', is_enabled: true },
  { id: 13, name: '创建用户权限', code: 'user:create', is_enabled: true },
];
const roles = [
  { id: 6, name: '用户', code: 'user', is_enabled: true },
  { id: 5, name: '协作者', code: 'collaborator', is_enabled: true },
  { id: 2, name: '管理员', code: 'admin', is_enabled: true },
];
const strategy = {
  ipv4_mode: 'WHITELIST',
  ipv6_mode: 'ALLOW_ALL',
  ip_scope: 'ALL',
  whitelist: ['192.0.2.0/24'],
  is_enabled: true,
  updated_at: time,
};

function reply(route: Route, data: unknown, status = 200, code = 'OK') {
  return route.fulfill({ status, json: { code, trace_id: 'v08a-e2e', data } });
}

async function session(page: Page, perms: string[] | null) {
  await page.route('**/api/users/me', (route) =>
    perms
      ? reply(route, {
          ...account,
          id: 7,
          nickname: '值班员',
          username: 'operator',
          roles: [],
          perms,
        })
      : reply(route, null, 401, 'AUTH_UNAUTHORIZED'),
  );
  await page.route('**/api/notices**', (route) =>
    reply(route, { items: [], total: 0, page: 1, page_size: 5 }),
  );
}

test('admin routes require authentication and honor independent read permissions', async ({
  page,
}) => {
  await session(page, null);
  await page.goto('/admin/users');
  await expect(page).toHaveURL(/\/login\?redirect=\/admin\/users$/);

  await session(page, []);
  await page.goto('/admin/users');
  await expect(page).toHaveURL('/forbidden');
  await expect(page.getByRole('heading', { name: '访问被拒绝' })).toBeVisible();

  await session(page, ['role:view']);
  await page.route('**/api/admin/roles', (route) => reply(route, [roles[0]]));
  await page.goto('/');
  const management = page.getByRole('menubar').getByRole('link', { name: /管理/ });
  await expect(management).toHaveAttribute('href', '/admin/roles');
  await page.getByRole('menubar').focus();
  await page.keyboard.press('End');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/admin/roles');
  await expect(page.locator('main').getByText('角色管理', { exact: true })).toBeVisible();
  const group = page.locator('aside').getByRole('button', { name: '权限管理' });
  await expect(group).toHaveAttribute('aria-expanded', 'false');
  await group.press('Enter');
  const roleLink = page.locator('aside').getByRole('link', { name: '角色管理' });
  await expect(roleLink).toBeVisible();
  await expect(roleLink).toHaveClass(/active-route/);
  await group.press('Space');
  await expect(roleLink).toBeHidden();
  await expect(page.getByText('当前权限只允许查看角色列表')).toBeVisible();
});

test('user update, reset and role assignment keep their separate contracts', async ({ page }) => {
  await session(page, ['user:view:all', 'user:update', 'role:assign', 'role:view:all']);
  let user = { ...account };
  await page.route('**/api/admin/users?**', (route) =>
    reply(route, { items: [user], total: 1, page: 1, page_size: 15 }),
  );
  await page.route('**/api/admin/roles', (route) => reply(route, roles));
  await page.route('**/api/admin/users/9', (route) => {
    user = { ...user, ...route.request().postDataJSON() };
    return reply(route, user);
  });
  await page.route('**/api/admin/users/9/roles', (route) => reply(route, null));
  await page.goto('/admin/users');
  await expect(page.getByRole('button', { name: '+ 创建' })).toHaveCount(0);
  await page.getByRole('button', { name: '编辑昵称' }).click();
  await page.getByPlaceholder('请输入新昵称').fill('Alice 修改');
  await page.getByRole('button', { name: '保存修改' }).click();
  await expect(page.getByRole('cell', { name: 'Alice 修改' })).toBeVisible();

  await page.getByRole('button', { name: '重设密码' }).click();
  const reset = page.getByRole('dialog', { name: '重设密码' });
  await expect(reset.getByRole('button', { name: '确认修改' })).toBeDisabled();
  await reset.getByPlaceholder('请输入符合站点要求的新密码').fill('Demo-only-pass-9!');
  const password = page.waitForRequest((request) => request.method() === 'PUT');
  await reset.getByRole('button', { name: '确认修改' }).click();
  expect((await password).postDataJSON()).toEqual({ reset_password: 'Demo-only-pass-9!' });

  await page.getByRole('button', { name: '设置用户组' }).click();
  const roleDialog = page.getByRole('dialog', { name: '分配角色' });
  await roleDialog.locator('.p-multiselect').click();
  await page.getByRole('option', { name: '协作者' }).click();
  await expect(page.getByRole('option', { name: '管理员' })).toHaveCount(0);
  await roleDialog.getByText('角色', { exact: true }).click();
  const roleRequest = page.waitForRequest((request) => request.url().endsWith('/users/9/roles'));
  await roleDialog.getByRole('button', { name: '确定' }).click();
  expect((await roleRequest).postDataJSON()).toEqual({ role_ids: [6, 5] });

  await page.getByRole('button', { name: '启用', exact: true }).click();
  const status = page.getByRole('dialog', { name: '确认账户状态' });
  await expect(status).toContainText('禁用 alice');
  await status.getByRole('button', { name: '取消' }).click();
  await expect(page.getByRole('button', { name: '启用', exact: true })).toBeVisible();
});

test('spreadsheet import previews legacy columns and submits browser-random values only on confirmation', async ({
  page,
}) => {
  await session(page, ['user:create']);
  const book = utils.book_new();
  utils.book_append_sheet(
    book,
    utils.aoa_to_sheet([['表头'], [], [], [], [], ['', '000912', '访客', 'A组']]),
    '导入',
  );
  const buffer = Buffer.from(write(book, { type: 'array', bookType: 'xlsx' }));
  let body: unknown;
  await page.route('**/api/admin/users/import', (route) => {
    body = route.request().postDataJSON();
    return reply(
      route,
      {
        created_count: 1,
        items: [
          {
            user: { ...account, username: '000912', nickname: 'A组访客' },
          },
        ],
      },
      201,
    );
  });
  await page.goto('/admin/users/import');
  await page.locator('input[type="file"]').setInputFiles({
    name: 'users.xlsx',
    mimeType: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    buffer,
  });
  await page.getByRole('button', { name: '解析文件' }).click();
  const preview = page.getByRole('dialog');
  await expect(preview.getByRole('cell', { name: '000912' })).toBeVisible();
  await expect(preview.getByText('逐人随机密码')).toBeVisible();
  await expect(preview.getByRole('columnheader', { name: '密码' })).toHaveCount(0);
  expect(body).toBeUndefined();
  await expect(preview.getByRole('button', { name: '导出' })).toHaveCount(0);
  await preview.getByRole('button', { name: '确认导入' }).click();
  await expect(page.getByRole('dialog', { name: '导入结果' })).toContainText('已创建 1 名用户');
  const request = body as {
    initial_password_mode: string;
    need_change_password: boolean;
    items: { username: string; student_no: string; nickname: string; password: string }[];
  };
  const { password, ...accountFields } = request.items[0] ?? {};
  expect(accountFields).toEqual({ username: '000912', student_no: '000912', nickname: 'A组访客' });
  expect(request.initial_password_mode).toBe('RANDOM_ALPHANUMERIC_10');
  expect(request.need_change_password).toBe(true);
  expect(!!password && /^[A-Za-z2-9]{10}$/.test(password) && !/[OoIl]/.test(password)).toBe(true);
  await expect(page.getByRole('columnheader', { name: '生成密码' })).toHaveCount(0);
  await page.getByRole('button', { name: '关闭', exact: true }).last().click();
  await expect(page.getByRole('dialog', { name: '导入结果' })).toHaveCount(0);
});

test('IP strategy reads by user ID and imports the server-reviewed normalized batch', async ({
  page,
}) => {
  await session(page, ['whitelist:view', 'whitelist:manage']);
  await page.route('**/api/admin/ip-strategies?**', (route) =>
    reply(route, {
      items: [
        {
          ...strategy,
          user_id: 9,
          username: 'alice',
          nickname: 'Alice',
          status: 'enabled',
          ipv4_cidr_count: 1,
          ipv6_cidr_count: 0,
        },
      ],
      total: 1,
      page: 1,
      page_size: 10,
    }),
  );
  await page.route('**/api/admin/users/9/ip-strategy', (route) => reply(route, strategy));
  await page.route('**/api/admin/ip-strategies/import/parse', (route) => {
    const { items } = route.request().postDataJSON();
    return reply(route, {
      valid_count: 1,
      error_count: 0,
      items: [{ ...items[0], user_id: 9, whitelist: [] }],
    });
  });
  await page.route('**/api/admin/ip-strategies/import', (route) =>
    reply(route, { imported_count: 1 }),
  );
  await page.goto('/admin/users/ip-strategies');
  await page.getByRole('textbox', { name: '用户 ID' }).fill('9');
  await page.getByRole('textbox', { name: '用户 ID' }).press('Enter');
  await expect(page.getByRole('cell', { name: /白名单.*1 个 IP/ })).toBeVisible();
  await page.getByRole('button', { name: '查看详情' }).click();
  await expect(page.getByRole('dialog', { name: '规则详情' })).toContainText('192.0.2.0/24');
  await page.getByRole('button', { name: '关闭', exact: true }).last().click();
  await page.locator('aside').getByRole('button', { name: '用户管理' }).press('Enter');
  await page
    .locator('aside')
    .getByRole('link', { name: /批量导入IP/ })
    .click();
  await page.getByRole('textbox', { name: '选择导入用户' }).fill('alice');
  await page.getByRole('button', { name: '预览配置' }).click();
  await expect(page.getByRole('button', { name: '批量导入', exact: true })).toBeEnabled();
  await page.getByRole('textbox', { name: '选择导入用户' }).fill('alice\nbob');
  await expect(page.getByRole('button', { name: '批量导入', exact: true })).toBeDisabled();
  await page.getByRole('textbox', { name: '选择导入用户' }).fill('alice');
  await page.getByRole('button', { name: '预览配置' }).click();
  await page.getByRole('button', { name: '批量导入', exact: true }).click();
  const request = page.waitForRequest((entry) => entry.url().endsWith('/ip-strategies/import'));
  await page.getByRole('button', { name: '确认导入' }).click();
  expect((await request).postDataJSON().items[0]).not.toHaveProperty('user_id');
  await expect(page.getByText('已更新 1 条 IP 策略。')).toBeVisible();
});

test('administrative logs page by cursor and an expired session returns to login', async ({
  page,
}) => {
  await session(page, ['login_log:view']);
  let expire = false;
  await page.route('**/api/admin/login-logs/stats', (route) =>
    reply(route, { total_count: 5, success_count: 4, failure_count: 1 }),
  );
  await page.route('**/api/admin/login-logs?**', (route) => {
    if (expire) return reply(route, null, 401, 'AUTH_UNAUTHORIZED');
    const older = new URL(route.request().url()).searchParams.has('cursor');
    return reply(route, {
      items: [
        {
          id: older ? 41 : 42,
          user_id: 9,
          username: older ? '较早记录' : 'alice',
          ip: '192.0.2.13',
          is_success: true,
          created_at: time,
        },
      ],
      has_more: !older,
      next_cursor: older ? null : 42,
    });
  });
  await page.goto('/admin/users/login-logs');
  await expect(page.getByText('80%', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: '下一页' }).press('Enter');
  await expect(page.getByRole('cell', { name: /较早记录/ })).toBeVisible();
  await page.getByRole('button', { name: '上一页' }).click();
  await expect(page.getByRole('cell', { name: /alice/ })).toBeVisible();
  const download = page.waitForEvent('download');
  await page.getByRole('button', { name: '导出', exact: true }).click();
  expect((await download).suggestedFilename()).toBe('登录日志.csv');
  expire = true;
  await page.getByRole('button', { name: '刷新', exact: true }).click();
  await expect(page).toHaveURL(/\/login\?redirect=\/admin\/users\/login-logs$/);
});

test('read-only permission catalog and authorized role binding use separate surfaces', async ({
  page,
}) => {
  await session(page, ['perm:view', 'role:view:all', 'role:update']);
  await page.route('**/api/admin/permissions', (route) => reply(route, permissions));
  await page.route('**/api/admin/roles', (route) => reply(route, [roles[0]]));
  await page.route('**/api/admin/roles/6/users?**', (route) =>
    reply(route, { items: [account], total: 1, page: 1, page_size: 10 }),
  );
  await page.route('**/api/admin/roles/6/permissions', (route) => reply(route, [permissions[0]]));
  await page.goto('/admin/permissions');
  await expect(page.getByRole('cell', { name: 'user:view:all' })).toBeVisible();
  await expect(page.getByRole('button', { name: '添加权限' })).toHaveCount(0);
  await page.getByRole('button', { name: '查看权限' }).first().click();
  await expect(page.getByRole('dialog', { name: '查看权限' })).toBeVisible();

  await page.goto('/admin/roles?mode=members');
  await expect(page.locator('main').getByText('用户角色管理', { exact: true })).toBeVisible();
  await expect(page.getByRole('cell', { name: 'alice', exact: true })).toBeVisible();
  await page.goto('/admin/roles');
  await page.getByRole('button', { name: '编辑权限' }).click();
  const editor = page.getByRole('dialog', { name: '编辑权限' });
  await expect(editor.getByRole('cell', { name: 'user:create' })).toBeVisible();
  await editor.getByRole('row', { name: /user:create/ }).click();
  const write = page.waitForRequest((entry) => entry.method() === 'PUT');
  await editor.getByRole('button', { name: '确认保存' }).click();
  expect((await write).postDataJSON().permission_ids).toEqual([12, 13]);
});

test('online session revocation requires the explicit confirmation', async ({ page }) => {
  await session(page, ['online:view', 'online:delete']);
  let online = true;
  await page.route('**/api/admin/online-users?**', (route) =>
    reply(route, {
      items: online
        ? [
            {
              user_id: 9,
              username: 'alice',
              roles: ['user'],
              login_at: time,
              login_ip: '192.0.2.13',
              expires_at: time,
              ttl_secs: 1440,
            },
          ]
        : [],
      total: online ? 1 : 0,
      page: 1,
      page_size: 10,
    }),
  );
  await page.route('**/api/admin/online-users/9', (route) => {
    online = false;
    return reply(route, null);
  });
  await page.goto('/admin/users/online');
  await expect(page.getByText('24分钟')).toBeVisible();
  await page.getByRole('button', { name: '下线用户' }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: '取消' }).click();
  expect(online).toBe(true);
  await page.getByRole('button', { name: '下线用户' }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: '确认下线' }).click();
  await expect(page.getByText('暂无在线用户')).toBeVisible();
});
