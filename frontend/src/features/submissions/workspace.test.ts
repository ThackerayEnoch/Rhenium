import { expect, it, vi } from 'vite-plus/test';
import { ApiError } from '@/api/errors';
import { createAuthSession } from '@/features/auth/session';
import { createSubmissionWorkspace } from './workspace';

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
