import { expect, test, type Page, type Route } from '@playwright/test';

const user = {
  id: 7,
  username: 'alice',
  nickname: 'Alice',
  password_initialized: true,
  perms: [],
  roles: [],
};
const language = { id: 1, name: 'C++ 17', is_spj: true, sort_order: 1 };
const problem = {
  id: 42,
  title: '策略题',
  description: '题面',
  examples: [],
  tags: [],
  languages: [language],
  time_limit_ms: 1000,
  memory_limit_mb: 128,
  submission_count: 0,
  ac_count: 0,
  visibility: 1,
};
function ok(route: Route, data: unknown) {
  return route.fulfill({ json: { code: 'OK', message: 'ok', trace_id: 'policy-e2e', data } });
}

async function setup(page: Page, mode: 'pending' | 'failed' | 'closed' | 'open') {
  let policyMode = mode;
  let posts = 0;
  await page.route('**/api/users/me', (route) => ok(route, user));
  await page.route('**/api/problems/42', (route) => ok(route, problem));
  await page.route('**/api/languages', (route) => ok(route, [language]));
  await page.route('**/api/system/feature-policy', async (route) => {
    if (policyMode === 'pending') return new Promise(() => {});
    if (policyMode === 'failed')
      return route.fulfill({ status: 503, json: { code: 'SERVICE_UNAVAILABLE' } });
    return ok(route, {
      allow_avatar_upload: true,
      allow_profile_update: true,
      allow_submission: policyMode === 'open',
      allow_issue_feedback: true,
    });
  });
  await page.route('**/api/submissions', (route) => {
    if (route.request().method() !== 'POST') return route.continue();
    posts += 1;
    return ok(route, { submit_id: 90, status: 5 });
  });
  await page.goto('/problems/42', { waitUntil: 'domcontentloaded' });
  return {
    setMode: (next: typeof mode) => {
      policyMode = next;
    },
    posts: () => posts,
  };
}

test('pending and failed policy states disable the real submit form and preserve code', async ({
  page,
}) => {
  const state = await setup(page, 'pending');
  const submit = page.getByRole('button', { name: '提交解答' });
  await expect(submit).toBeDisabled();
  state.setMode('failed');
  await page.reload({ waitUntil: 'domcontentloaded' });
  await expect(page.getByText('暂时无法读取提交设置')).toBeVisible();
  await expect(submit).toBeDisabled();
  expect(state.posts()).toBe(0);
});

test('closed policy blocks Enter and open policy permits one real form submission', async ({
  page,
}) => {
  const state = await setup(page, 'closed');
  const submit = page.getByRole('button', { name: '提交解答' });
  await expect(submit).toBeDisabled();
  await submit.press('Enter');
  expect(state.posts()).toBe(0);
  state.setMode('open');
  await page.reload({ waitUntil: 'domcontentloaded' });
  await expect(submit).toBeEnabled();
  await submit.click();
  const dialog = page.getByRole('dialog', { name: '代码提交' });
  await expect(dialog).toBeVisible();
  await dialog.locator('.cm-content').click();
  await page.keyboard.insertText('int main() {}');
  await dialog.getByRole('button', { name: '提交代码' }).press('Enter');
  await expect.poll(state.posts).toBe(1);
});

test('deep-link waits for policy before opening editor and requires manual submit', async ({
  page,
}) => {
  let policyRoute: Route | undefined;
  let posts = 0;
  await page.route('**/api/users/me', (route) => ok(route, user));
  await page.route('**/api/problems/42', (route) => ok(route, problem));
  await page.route('**/api/languages', (route) => ok(route, [language]));
  await page.route('**/api/system/feature-policy', (route) => {
    policyRoute = route;
    return new Promise(() => {});
  });
  await page.route('**/api/submissions', (route) => {
    posts += 1;
    return ok(route, { submit_id: 91, status: 5 });
  });
  await page.goto('/problems/42?submit=1', { waitUntil: 'domcontentloaded' });
  await page.waitForTimeout(500);
  await expect(page.getByRole('dialog', { name: '代码提交' })).toHaveCount(0);
  if (!policyRoute) throw new Error('policy request was not pending');
  await policyRoute.fulfill({
    json: {
      code: 'OK',
      message: 'ok',
      trace_id: 'policy-deep-link',
      data: {
        allow_avatar_upload: true,
        allow_profile_update: true,
        allow_submission: true,
        allow_issue_feedback: true,
      },
    },
  });
  const dialog = page.getByRole('dialog', { name: '代码提交' });
  await expect(dialog).toBeVisible();
  expect(posts).toBe(0);
  await dialog.locator('.cm-content').click();
  await page.keyboard.insertText('int main() {}');
  await dialog.getByRole('button', { name: '提交代码' }).press('Enter');
  await expect.poll(() => posts).toBe(1);
});

test('practice and contest pages retain the editor through a live denial, then recover manually', async ({
  page,
}) => {
  for (const contest of [false, true]) {
    let policy: 'open' | 'closed' = 'open';
    let posts = 0;
    let statusReads = 0;
    await page.route('**/api/users/me', (route) => ok(route, user));
    await page.route('**/api/problems/42', (route) => ok(route, problem));
    await page.route('**/api/languages', (route) => ok(route, [language]));
    await page.route('**/api/system/feature-policy', (route) =>
      ok(route, {
        allow_avatar_upload: true,
        allow_profile_update: true,
        allow_submission: policy === 'open',
        allow_issue_feedback: true,
      }),
    );
    await page.route('**/api/submissions', (route) => {
      posts += 1;
      if (posts === 1) {
        policy = 'closed';
        return route.fulfill({
          status: 403,
          json: { code: 'FEATURE_DISABLED', data: { feature: 'submission' } },
        });
      }
      return ok(route, { submit_id: contest ? 92 : 91, status: 5 });
    });
    await page.route('**/api/submissions/*/status', (route) => {
      statusReads += 1;
      return ok(route, {
        submit_id: contest ? 92 : 91,
        status: statusReads === 1 ? 5 : 0,
        queue_ahead: 0,
        time_ms: 3,
        memory_kb: 64,
        updated_at: 1,
      });
    });
    if (contest) {
      await page.route('**/api/contests/9', (route) =>
        ok(route, {
          id: 9,
          title: '竞赛题',
          phase: 'running',
          is_registered: true,
          can_manage: false,
        }),
      );
      await page.route('**/api/contests/9/problems', (route) =>
        ok(route, [{ problem_id: 42, display_seq: 0, submission_count: 0, ac_count: 0 }]),
      );
      await page.route('**/api/contests/9/problems/0', (route) =>
        ok(route, { ...problem, problem_id: 42, display_seq: 0 }),
      );
      await page.goto('/contests/9/problems/0', { waitUntil: 'domcontentloaded' });
    } else {
      await page.goto('/problems/42', { waitUntil: 'domcontentloaded' });
    }
    await page.getByRole('button', { name: '提交解答' }).click();
    const dialog = page.getByRole('dialog', { name: '代码提交' });
    await dialog.locator('.cm-content').click();
    await page.keyboard.insertText('int main() {}');
    await dialog.getByRole('button', { name: '提交代码' }).press('Enter');
    await expect(
      page.locator('p[role="status"]').filter({ hasText: '当前暂不允许提交评测。' }),
    ).toBeVisible();
    await expect(dialog.locator('.cm-content')).toHaveText('int main() {}');
    expect(posts).toBe(1);
    await dialog.getByRole('button', { name: '提交代码' }).press('Enter');
    expect(posts).toBe(1);
    policy = 'open';
    await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
    await page.waitForTimeout(100);
    await dialog.getByRole('button', { name: '提交代码' }).press('Enter');
    await expect.poll(() => posts).toBe(2);
    await expect.poll(() => statusReads).toBeGreaterThan(0);
    await page.unroute('**/api/users/me');
    await page.unroute('**/api/problems/42');
    await page.unroute('**/api/languages');
    await page.unroute('**/api/system/feature-policy');
    await page.unroute('**/api/submissions');
    await page.unroute('**/api/submissions/*/status');
    if (contest) {
      await page.unroute('**/api/contests/9');
      await page.unroute('**/api/contests/9/problems');
      await page.unroute('**/api/contests/9/problems/0');
    }
  }
});

test('policy read failure inside an open modal keeps code and blocks submit until retry', async ({
  page,
}) => {
  let fail = false;
  let posts = 0;
  let reads = 0;
  await page.route('**/api/users/me', (route) => ok(route, user));
  await page.route('**/api/problems/42', (route) => ok(route, problem));
  await page.route('**/api/languages', (route) => ok(route, [language]));
  await page.route('**/api/system/feature-policy', (route) => {
    reads += 1;
    if (fail) return route.fulfill({ status: 503, json: { code: 'SERVICE_UNAVAILABLE' } });
    return ok(route, {
      allow_avatar_upload: true,
      allow_profile_update: true,
      allow_submission: true,
      allow_issue_feedback: true,
    });
  });
  await page.route('**/api/submissions', (route) => {
    posts += 1;
    return ok(route, { submit_id: 93, status: 5 });
  });
  await page.goto('/problems/42', { waitUntil: 'domcontentloaded' });
  await page.getByRole('button', { name: '提交解答' }).click();
  const dialog = page.getByRole('dialog', { name: '代码提交' });
  await dialog.locator('.cm-content').click();
  await page.keyboard.insertText('int main() {}');
  fail = true;
  await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
  await expect(dialog.getByText('暂时无法读取提交设置')).toBeVisible();
  await expect(dialog.locator('.cm-content')).toHaveText('int main() {}');
  await expect(dialog.getByRole('button', { name: '提交代码' })).toBeDisabled();
  expect(posts).toBe(0);
  fail = false;
  await dialog.getByRole('button', { name: '重试读取设置' }).click();
  await expect.poll(() => reads).toBeGreaterThan(1);
  await expect(dialog.getByRole('button', { name: '提交代码' })).toBeEnabled();
  await dialog.getByRole('button', { name: '提交代码' }).press('Enter');
  await expect.poll(() => posts).toBe(1);
});

test('admitted pending submission reaches Accepted while policy closes', async ({ page }) => {
  let allowSubmission = true;
  let posts = 0;
  let statusReads = 0;
  await page.route('**/api/users/me', (route) => ok(route, user));
  await page.route('**/api/problems/42', (route) => ok(route, problem));
  await page.route('**/api/languages', (route) => ok(route, [language]));
  await page.route('**/api/system/feature-policy', (route) =>
    ok(route, {
      allow_avatar_upload: true,
      allow_profile_update: true,
      allow_submission: allowSubmission,
      allow_issue_feedback: true,
    }),
  );
  await page.route('**/api/submissions', (route) => {
    posts += 1;
    return ok(route, { submit_id: 94, status: 5 });
  });
  await page.route('**/api/submissions/94/status', (route) => {
    statusReads += 1;
    return ok(route, {
      submit_id: 94,
      status: statusReads === 1 ? 5 : 0,
      queue_ahead: 0,
      time_ms: 3,
      memory_kb: 64,
      updated_at: statusReads,
    });
  });
  await page.goto('/problems/42', { waitUntil: 'domcontentloaded' });
  await page.getByRole('button', { name: '提交解答' }).click();
  const editor = page.getByRole('dialog', { name: '代码提交' });
  await editor.locator('.cm-content').click();
  await page.keyboard.insertText('int main() {}');
  await editor.getByRole('button', { name: '提交代码' }).press('Enter');
  await expect.poll(() => posts).toBe(1);
  allowSubmission = false;
  await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
  await expect(page.getByRole('dialog', { name: '提交状态' })).toBeVisible();
  await expect.poll(() => statusReads).toBeGreaterThanOrEqual(2);
  await expect(page.getByRole('dialog', { name: '提交状态' }).getByText('Accepted')).toBeVisible();
  const terminalReads = statusReads;
  await page.waitForTimeout(250);
  expect(statusReads).toBe(terminalReads);
  expect(posts).toBe(1);
});
