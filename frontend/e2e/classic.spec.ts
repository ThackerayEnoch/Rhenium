import { test, expect } from '@playwright/test';
for (const width of [1920, 1440, 1366, 768, 390]) {
  test(`classic pages fit at ${width}px`, async ({ page }) => {
    const errors: string[] = [];
    page.on('pageerror', (e) => errors.push(e.message));
    await page.setViewportSize({
      width,
      height:
        width === 390
          ? 844
          : width === 768
            ? 1024
            : width === 1366
              ? 768
              : width === 1920
                ? 1080
                : 900,
    });
    for (const [route, title] of [
      ['/', '系统公告'],
      ['/login', '欢迎来到 UJNOJ!'],
      ['/problems', '题目列表'],
      ['/admin/problems', '题目列表'],
    ] as const) {
      await page.goto(route);
      await expect(page.getByRole('heading', { name: title })).toBeVisible();
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
        width,
      );
      await page.getByRole('button', { name: '切换深色' }).click();
      await page.reload();
      await expect(page.getByRole('button', { name: '切换浅色' })).toBeVisible();
      await page.getByRole('button', { name: '切换浅色' }).click();
    }
    expect(errors).toEqual([]);
  });
}
test('navigation, modal keyboard, and preview isolation', async ({ page }) => {
  const requests: string[] = [];
  page.on('request', (req) => {
    if (new URL(req.url()).pathname.startsWith('/api/')) requests.push(req.url());
  });
  await page.goto('/');
  await page.getByText('关于程序设计课程在线评测系统的使用说明').click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.getByLabel('用户菜单').click();
  await page.getByRole('link', { name: '登录' }).click();
  await page.getByRole('button', { name: '登录', exact: true }).click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.goto('/admin/problems');
  await page.getByText('隐藏题目').first().click();
  await page.getByRole('button', { name: '确认' }).click();
  await expect(page.getByText('已更新预览状态')).toBeVisible();
  expect(requests).toEqual([]);
});
test('filters, paging, direct entry and errors', async ({ page }) => {
  await page.goto('/problems');
  await page.getByLabel('下一页').click();
  await page.reload();
  await expect(page.getByLabel('上一页')).toBeEnabled();
  await page.getByLabel('搜索题目').fill('无此题');
  await page.getByText('清空筛选').click();
  await page.getByRole('button', { name: '字符串', exact: true }).click();
  await expect(page.locator('tbody tr')).toHaveCount(1);
  await page.goto('/forbidden');
  await expect(page.getByText('403')).toBeVisible();
  await page.goto('/unknown');
  await expect(page.getByText('404')).toBeVisible();
});

test('classic desktop geometry follows the reference at 1440px', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  async function box(
    selector: string,
    expected: Partial<Record<'x' | 'y' | 'width' | 'height', number>>,
  ) {
    const target = page.locator(selector).first();
    await expect(target).toBeVisible();
    const actual = await target.boundingBox();
    for (const key of ['x', 'y', 'width', 'height'] as const) {
      const value = expected[key];
      if (value !== undefined)
        expect(Math.abs((actual?.[key] ?? -1) - value), `${selector} ${key}`).toBeLessThanOrEqual(
          2,
        );
    }
  }
  await page.goto('/');
  await box('.top', { height: 56 });
  await box('.top nav a', { x: 211, width: 98, height: 39 });
  await box('.banner', { x: 174, y: 112, width: 1092, height: 254 });
  await box('.notices h1', { y: 395, height: 57 });
  await page.goto('/login');
  await box('.login', { x: 524, y: 294, width: 392, height: 312 });
  await box('.login .field', { width: 350, height: 37 });
  await page.goto('/problems');
  await box('.filters', { x: 28, y: 84, width: 1038 });
  await box('.field', { x: 137, width: 758, height: 38 });
  await box('.summary', { x: 1088, width: 317 });
  await box('td', { y: 296, height: 54 });
  await page.locator('tbody tr').first().hover();
  await expect(page.locator('.statistics h2')).toHaveText('A + B Problem');
  await page.goto('/admin/problems');
  await box('.sidebar', { width: 216 });
  await box('.top', { height: 49 });
  await box('h1', { x: 262, y: 88 });
  await box('td', { x: 262, y: 255, height: 62 });
  await page.getByRole('switch').click();
  await expect(page.locator('tbody tr')).toHaveCount(4);
});

test('Classic tokens reach shadcn controls, navigation and the mobile menu', async ({ page }) => {
  await page.goto('/login');
  const login = page.getByRole('button', { name: '登录', exact: true });
  await expect(login).toHaveCSS('border-radius', '6px');
  await expect(login).toHaveCSS('background-color', 'rgb(16, 185, 129)');
  await page.getByLabel('外观设置').click();
  const dark = page.getByRole('button', { name: '深色', exact: true });
  await dark.click();
  await expect(dark).toHaveAttribute('aria-pressed', 'true');
  await expect(login).toHaveCSS('background-color', 'rgb(4, 120, 87)');
  await page.keyboard.press('Escape');
  await expect(dark).toBeHidden();
  await expect(page.getByLabel('外观设置')).toBeFocused();
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/');
  const menu = page.getByRole('button', { name: '导航菜单' });
  await menu.click();
  await page.getByRole('link', { name: '题目', exact: true }).click();
  await expect(page.getByLabel('搜索题目')).toBeVisible();
  await expect(menu).toHaveAttribute('aria-expanded', 'false');
  await expect(page.getByRole('button', { name: '字符串', exact: true })).toHaveCSS(
    'background-color',
    'rgb(99, 102, 241)',
  );
});
