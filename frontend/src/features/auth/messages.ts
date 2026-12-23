import { ApiError } from '@/api/errors';

export function authErrorMessage(
  error: unknown,
  action: 'login' | 'register' | 'password' | 'profile',
) {
  if (!(error instanceof ApiError)) return '网络暂不可用，请检查连接后重试。';
  if (error.status >= 500) return error.message;
  if (error.serverMessage) return error.serverMessage;
  if (error.status === 429) return '操作过于频繁，请稍后再试。';
  if (error.code === 'AUTH_IP_BLOCKED') return '当前 IP 不在允许登录范围内。';
  if (error.code === 'AUTH_ACCOUNT_LOCKED') return '登录失败次数过多，账户已暂时锁定，请稍后重试。';
  if (action === 'login' && (error.status === 401 || error.code === 'AUTH_INVALID_CREDENTIALS'))
    return '用户名或密码不正确。';
  if (action === 'login' && error.status === 403 && error.code !== 'AUTH_IP_BLOCKED')
    return '当前账户暂时无法登录。';
  if (action === 'register' && error.status === 403) return '当前暂不开放注册。';
  if (action === 'register' && error.status === 409) return '用户名或其他注册信息已被使用。';
  if (action === 'password' && error.status === 400)
    return '密码不符合要求，或当前密码不正确。请检查后重试。';
  if (action === 'profile' && error.status === 400) return '资料内容无效，请检查填写内容后重试。';
  if (error.status === 401) return '登录状态已失效，请重新登录。';
  if (error.status === 403) return '当前账号暂不能执行此操作。';
  return '操作失败，请稍后重试。';
}
