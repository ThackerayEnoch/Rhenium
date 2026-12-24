import type { ApiEnvelope } from './client';

const handledAuthResponses = new WeakSet<Response>();

export function markAuthResponseHandled(response: Response) {
  handledAuthResponses.add(response);
}

export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    readonly traceId?: string,
    readonly serverMessage?: string,
    readonly authHandled = false,
  ) {
    super(messageFor(status, code));
  }
}

export function isAuthHandled(error: unknown): boolean {
  return error instanceof ApiError && error.authHandled;
}

function messageFor(status: number, code: string) {
  if (status >= 500) return '请求失败，请稍后重试';
  if (code === 'INITIAL_PASSWORD_MODE_UNAVAILABLE')
    return '固定初始密码模式不可用，请选择其他方式。';
  if (status === 401 || code === 'AUTH_UNAUTHORIZED' || code === 'AUTH_TOKEN_EXPIRED')
    return '请重新登录';
  if (status === 403 || code === 'PERM_FORBIDDEN') return '没有权限执行此操作';
  if (status === 404) return '请求的内容不存在';
  if (status === 429) return '请求过于频繁，请稍后再试';
  return '请求失败，请稍后重试';
}

export function apiErrorMessage(reason: unknown, fallback: string) {
  if (!(reason instanceof ApiError)) return fallback;
  if (reason.status >= 500) return reason.message;
  return reason.serverMessage ?? fallback;
}

// openapi-fetch separates non-2xx responses from successful envelopes.
export function unwrap<T>(result: { response: Response; data?: ApiEnvelope<T>; error?: unknown }) {
  const { data, response, error } = result;
  if (response.ok && data?.code === 'OK') return data.data;
  const body = data ?? error;
  const code =
    body && typeof body === 'object' && 'code' in body && typeof body.code === 'string'
      ? body.code
      : 'HTTP_ERROR';
  const trace =
    body && typeof body === 'object' && 'trace_id' in body && typeof body.trace_id === 'string'
      ? body.trace_id
      : undefined;
  const serverMessage =
    response.status >= 400 &&
    response.status < 500 &&
    body &&
    typeof body === 'object' &&
    'message' in body &&
    typeof body.message === 'string'
      ? body.message.trim() || undefined
      : undefined;
  throw new ApiError(
    response.status,
    code,
    trace,
    serverMessage,
    handledAuthResponses.has(response),
  );
}
