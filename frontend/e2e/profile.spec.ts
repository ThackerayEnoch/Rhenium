import { expect, test, type Page, type Route } from '@playwright/test';

test.use({ timezoneId: 'Asia/Shanghai' });

const me = {
  id: 7,
  username: 'zhoujx',
  nickname: '周景行',
  email: 'zhou@example.edu.cn',
  avatar_url: null,
  roles: [{ code: 'teacher', name: '教师' }],
  perms: ['user:update:nickname'],
  password_initialized: true,
  profile: {
    school: '济南大学',
    real_name: '周景行',
    signature: '专注算法设计与数据结构教学，欢迎交流题解与动态规划优化。',
  },
  stats: {
    rank: 4,
    solved_count: 159,
    submission_count: 265,
    ac_count: 159,
    last_solved_at: '2026-12-25T01:12:00Z',
  },
  created_at: '2026-09-01T00:00:00Z',
  updated_at: '2026-12-25T01:12:00Z',
};

const other = {
  ...me,
  id: 9,
  username: 'chenmb',
  nickname: '陈墨白',
  email: 'chen@example.edu.cn',
  roles: [],
  profile: {
    school: '济南大学',
    real_name: '陈墨白',
    signature: 'ICPC 区域赛集训队员。',
  },
  stats: {
    rank: 1,
    solved_count: 216,
    submission_count: 301,
    ac_count: 216,
    last_solved_at: '2026-12-25T03:40:00Z',
  },
};

function reply(route: Route, data: unknown, status = 200, code = 'OK') {
  return route.fulfill({ status, json: { code, message: code, trace_id: 'e2e-profile', data } });
}

async function mockProfileEnv(page: Page) {
  let currentMe = { ...me };
  let uploadedFilename: string | null = null;
  let uploadedBytes = 0;

  await page.route(
    (url) => url.pathname.startsWith('/api/'),
    (route) => {
      const url = new URL(route.request().url());
      switch (url.pathname) {
        case '/api/users/me':
          return reply(route, currentMe);
        case '/api/users/7':
          return reply(route, currentMe);
        case '/api/users/9':
          return reply(route, other);
        case '/api/users/me/avatar': {
          const rawBody = route.request().postDataBuffer();
          uploadedBytes = rawBody?.length ?? 0;
          const bodyText = rawBody?.toString('latin1') ?? '';
          const match = bodyText.match(/filename="([^"]+)"/);
          uploadedFilename = match?.[1] ?? null;
          const uploadedUrl = '/api/uploads/avatar/cropped_avatar_ok.png';
          currentMe = { ...currentMe, avatar_url: uploadedUrl };
          return reply(route, {
            url: uploadedUrl,
            filename: 'cropped_avatar_ok.png',
            content_type: 'image/png',
            size_bytes: uploadedBytes,
          });
        }
        case '/api/uploads/avatar/cropped_avatar_ok.png':
          return route.fulfill({ status: 200, contentType: 'image/png', body: '' });
        case '/api/system/feature-policy':
          return reply(route, {
            allow_avatar_upload: true,
            allow_profile_update: true,
            allow_submission: true,
            allow_issue_feedback: true,
          });
        case '/api/site/presentation':
          return reply(route, { site_name: 'Rhenium', subtitle: '', footer: '', banners: [] });
        default:
          return reply(route, null, 404, 'NOT_FOUND');
      }
    },
  );

  return {
    getUploadInfo: () => ({ filename: uploadedFilename, bytes: uploadedBytes }),
  };
}

for (const theme of ['light', 'dark']) {
  test(`own profile basic info and security tabs render cleanly in ${theme} mode`, async ({
    page,
  }, testInfo) => {
    await page.setViewportSize({ width: 1440, height: 900 });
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
    await mockProfileEnv(page);
    await page.goto('/users/7');

    await expect(page.getByRole('heading', { name: '周景行' })).toBeVisible();
    await expect(page.getByText('专注算法设计与数据结构教学')).toBeVisible();
    await expect(page.locator('#nprogress')).toHaveCount(0);
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth),
    ).toBe(true);

    await page.screenshot({
      path: testInfo.outputPath(`profile-basic-1440-${theme}.png`),
      animations: 'disabled',
      fullPage: true,
    });

    await page.getByRole('menuitem', { name: '安全设置' }).click();
    await expect(page).toHaveURL('/users/7?tab=security');
    await expect(page.getByRole('heading', { name: '修改登录密码' })).toBeVisible();
    await page.locator('#profile-new-password').fill('Rhenium2026');
    await page.locator('#profile-confirm-password').fill('Rhenium2026');
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth),
    ).toBe(true);

    await page.screenshot({
      path: testInfo.outputPath(`profile-security-1440-${theme}.png`),
      animations: 'disabled',
      fullPage: true,
    });
  });
}

test('profile responsive views and guest isolation hold without horizontal overflow', async ({
  page,
}, testInfo) => {
  await mockProfileEnv(page);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/users/7');
  await expect(page.getByRole('heading', { name: '周景行' })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(
    true,
  );
  await page.screenshot({
    path: testInfo.outputPath('profile-basic-390-light.png'),
    animations: 'disabled',
    fullPage: true,
  });

  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto('/users/9?tab=security');
  await expect(page.getByRole('heading', { name: '陈墨白' })).toBeVisible();
  await expect(page.getByRole('button', { name: '返回排行榜' })).toBeVisible();
  await expect(page.getByRole('menuitem', { name: '安全设置' })).toHaveCount(0);
});

for (const theme of ['light', 'dark']) {
  test(`rectangular avatar opens crop dialog, adjusts, renames on frontend, and uploads in ${theme} mode`, async ({
    page,
  }, testInfo) => {
    await page.setViewportSize({ width: 1440, height: 900 });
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
    const { getUploadInfo } = await mockProfileEnv(page);
    await page.goto('/users/7');
    await expect(page.getByRole('heading', { name: '周景行' })).toBeVisible();

    // Generate a real 640x360 rectangular PNG in the browser
    const rectPngBase64 = await page.evaluate(() => {
      const canvas = document.createElement('canvas');
      canvas.width = 640;
      canvas.height = 360;
      const ctx = canvas.getContext('2d')!;
      const grad = ctx.createLinearGradient(0, 0, 640, 360);
      grad.addColorStop(0, '#0f766e');
      grad.addColorStop(0.5, '#10b981');
      grad.addColorStop(1, '#3b82f6');
      ctx.fillStyle = grad;
      ctx.fillRect(0, 0, 640, 360);
      ctx.fillStyle = 'rgba(255,255,255,0.22)';
      ctx.beginPath();
      ctx.arc(320, 180, 110, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = '#ffffff';
      ctx.font = 'bold 64px sans-serif';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText('RHENIUM', 320, 180);
      return canvas.toDataURL('image/png').split(',')[1]!;
    });

    await page.locator('input[type="file"]').setInputFiles({
      name: '我的宽屏矩形头像.png',
      mimeType: 'image/png',
      buffer: Buffer.from(rectPngBase64, 'base64'),
    });

    const dialog = page.getByRole('dialog', { name: '调整头像' });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByText('原文件：我的宽屏矩形头像.png')).toBeVisible();

    await dialog.getByRole('button', { name: '放大' }).click();
    await dialog.getByRole('button', { name: '放大' }).click();
    await expect(dialog.getByText('130%')).toBeVisible();

    // Drag the crop canvas slightly
    const stage = dialog.getByRole('application', { name: '头像裁剪画布' });
    const box = await stage.boundingBox();
    expect(box).not.toBeNull();
    if (box) {
      await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
      await page.mouse.down();
      await page.mouse.move(box.x + box.width / 2 + 45, box.y + box.height / 2 - 20);
      await page.mouse.up();
    }

    await page.screenshot({
      path: testInfo.outputPath(`profile-avatar-crop-1440-${theme}.png`),
      animations: 'disabled',
    });

    await dialog.getByRole('button', { name: '上传头像' }).click();
    await expect(dialog).toBeHidden();
    await expect(page.getByText('头像已更新。')).toBeVisible();

    const uploaded = getUploadInfo();
    expect(uploaded.filename).toMatch(/^avatar-7-\d+\.(?:webp|png)$/);
    expect(uploaded.bytes).toBeGreaterThan(500);
  });
}
