import { describe, expect, it } from 'vite-plus/test';
import { ApiError } from '@/api/errors';
import { authErrorMessage } from './messages';

describe('authentication error messages', () => {
  it('maps login risk responses without exposing server diagnostics', () => {
    expect(authErrorMessage(new ApiError(401, 'AUTH_INVALID_CREDENTIALS'), 'login')).toContain(
      '用户名或密码',
    );
    expect(authErrorMessage(new ApiError(403, 'AUTH_ACCOUNT_LOCKED'), 'login')).toContain(
      '暂时锁定',
    );
    expect(authErrorMessage(new ApiError(403, 'AUTH_IP_BLOCKED'), 'login')).toContain('IP');
    expect(authErrorMessage(new ApiError(429, 'RATE_LIMIT_EXCEEDED'), 'login')).toContain('频繁');
    expect(authErrorMessage(new ApiError(403, 'PERM_FORBIDDEN'), 'login')).not.toContain('private');
  });

  it('distinguishes registration and password failures', () => {
    expect(authErrorMessage(new ApiError(403, 'PERM_FORBIDDEN'), 'register')).toContain(
      '不开放注册',
    );
    expect(authErrorMessage(new ApiError(409, 'USER_ALREADY_EXISTS'), 'register')).toContain(
      '已被使用',
    );
    expect(authErrorMessage(new ApiError(400, 'USER_PASSWORD_MISMATCH'), 'password')).toContain(
      '当前密码',
    );
    expect(authErrorMessage(new ApiError(500, 'INTERNAL_ERROR'), 'password')).not.toContain(
      'INTERNAL_ERROR',
    );
  });
});
