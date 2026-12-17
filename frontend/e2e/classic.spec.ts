import { expect, test } from '@playwright/test';

for (const viewport of [
  { width: 1920, height: 1080 },
  { width: 1440, height: 900 },
  { width: 1366, height: 768 },
  { width: 768, height: 1024 },
  { width: 390, height: 844 },
]) {
  test(`V01 foundation renders without horizontal overflow at ${viewport.width}px`, async ({
    page,
  }) => {
    const errors: string[] = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.setViewportSize(viewport);
    await page.goto('/');

    await expect(page.getByRole('heading', { name: 'Rhenium 在线评测系统' })).toBeVisible();
    await expect(page.getByText('业务页面尚未迁移')).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
      viewport.width,
    );
    expect(errors).toEqual([]);
  });
}

test('forbidden and unknown routes render explicit error states', async ({ page }) => {
  await page.goto('/forbidden');
  await expect(page.getByText('403', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: '返回首页' }).click();
  await expect(page).toHaveURL('/');

  await page.goto('/not-a-rhenium-route');
  await expect(page.getByText('404', { exact: true })).toBeVisible();
});
