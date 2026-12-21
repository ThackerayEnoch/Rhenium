import { expect, it, vi } from 'vite-plus/test';
import { ApiError } from '@/api/errors';
import { apiClient } from '@/api/client';
import { createAuthSession } from '@/features/auth/session';
import { refreshSavedPolicy } from '@/features/policy/queries';
import { submitCode } from './api';
import { createSubmissionWorkspace } from './workspace';

vi.mock('./api', async () => {
  const actual = await vi.importActual<typeof import('./api')>('./api');
  return { ...actual, submitCode: vi.fn() };
});

const user = {
  id: 7,
  username: 'alice',
  nickname: 'Alice',
  password_initialized: true,
  perms: [],
  roles: [],
};

it('keeps the same problem draft separate in practice and each contest and clears them at logout', async () => {
  const auth = createAuthSession({
    getCurrentUser: async () => {
      throw new ApiError(401, 'AUTH_UNAUTHORIZED');
    },
    login: async () => user,
    register: vi.fn(),
    logout: vi.fn(),
    firstPassword: vi.fn(),
    changePassword: vi.fn(),
  });
  const workspace = createSubmissionWorkspace(auth);
  try {
    await auth.login({ username: 'alice', password: 'secret' });
    const practice = workspace.open(71);
    const firstContest = workspace.open(71, 42);
    const secondContest = workspace.open(71, 43);
    expect(practice).toBeDefined();
    expect(firstContest).toBeDefined();
    expect(secondContest).toBeDefined();
    if (!practice || !firstContest || !secondContest)
      throw new Error('Expected authenticated draft');
    practice.code = 'practice';
    firstContest.code = 'first contest';
    secondContest.code = 'second contest';
    expect(workspace.open(71)?.code).toBe('practice');
    expect(workspace.open(71, 42)?.code).toBe('first contest');
    expect(workspace.open(71, 43)?.code).toBe('second contest');

    await auth.logout();
    expect(workspace.getDraft(71)).toBeUndefined();
    expect(workspace.getDraft(71, 42)).toBeUndefined();
    expect(workspace.getDraft(71, 43)).toBeUndefined();
  } finally {
    workspace.dispose();
  }
});

it('blocks direct submit until policy is explicitly open and preserves the draft', async () => {
  const auth = createAuthSession({
    getCurrentUser: async () => {
      throw new ApiError(401, 'AUTH_UNAUTHORIZED');
    },
    login: async () => user,
    register: vi.fn(),
    logout: vi.fn(),
    firstPassword: vi.fn(),
    changePassword: vi.fn(),
  });
  const workspace = createSubmissionWorkspace(auth);
  const get = vi.spyOn(apiClient, 'GET');
  const post = vi.mocked(submitCode);
  try {
    await auth.login({ username: 'alice', password: 'secret' });
    const draft = workspace.open(71);
    if (!draft) throw new Error('Expected authenticated draft');
    draft.code = 'int main() {}';
    draft.language = 1;
    await workspace.submit(71, [{ id: 1 }]);
    expect(post).not.toHaveBeenCalled();
    expect(draft.code).toBe('int main() {}');

    get.mockResolvedValue({
      response: new Response(),
      data: { code: 'OK', message: 'ok', trace_id: 'test', data: null },
    } as never);
    get.mockRejectedValueOnce(new Error('offline'));
    await refreshSavedPolicy(auth, 'site.features');
    await workspace.submit(71, [{ id: 1 }]);
    expect(post).not.toHaveBeenCalled();

    get.mockResolvedValue({
      response: new Response(),
      data: {
        code: 'OK',
        message: 'ok',
        trace_id: 'test',
        data: {
          allow_avatar_upload: true,
          allow_profile_update: true,
          allow_submission: false,
          allow_issue_feedback: true,
        },
      },
    } as never);
    await refreshSavedPolicy(auth, 'site.features');
    await workspace.submit(71, [{ id: 1 }]);
    expect(post).not.toHaveBeenCalled();

    get.mockResolvedValue({
      response: new Response(),
      data: {
        code: 'OK',
        message: 'ok',
        trace_id: 'test',
        data: {
          allow_avatar_upload: true,
          allow_profile_update: true,
          allow_submission: true,
          allow_issue_feedback: true,
        },
      },
    } as never);
    post.mockResolvedValue({ submit_id: 9, status: 5 });
    await refreshSavedPolicy(auth, 'site.features');
    await workspace.submit(71, [{ id: 1 }]);
    expect(post).toHaveBeenCalledTimes(1);
  } finally {
    get.mockRestore();
    workspace.dispose();
  }
});
