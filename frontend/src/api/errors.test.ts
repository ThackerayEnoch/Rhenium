import { describe, expect, it } from 'vite-plus/test';
import { ApiError, apiErrorMessage, unwrap } from './errors';

function rejected(status: number, body: unknown) {
  try {
    unwrap({ response: new Response(null, { status }), error: body });
  } catch (error) {
    if (error instanceof ApiError) return error;
    throw error;
  }
  throw new Error('Expected an API error');
}

describe('API error messages', () => {
  it.each([400, 403, 409, 499])('retains the trimmed server message for HTTP %i', (status) => {
    const error = rejected(status, {
      code: 'VALIDATION_FAILED',
      trace_id: 'trace',
      message: '  时间限制需在 100 至 30000 ms 之间 \n',
    });
    expect(error.serverMessage).toBe('时间限制需在 100 至 30000 ms 之间');
    expect(error.traceId).toBe('trace');
    expect(apiErrorMessage(error, '本地提示')).toBe(error.serverMessage);
  });

  it.each([' ', undefined, null, 42])('ignores an unusable server message %j', (message) => {
    const error = rejected(400, { message });
    expect(error.serverMessage).toBeUndefined();
    expect(apiErrorMessage(error, '本地提示')).toBe('本地提示');
  });

  it.each([302, 500, 503])('drops raw messages on HTTP %i', (status) => {
    const error = rejected(status, { code: 'VALIDATION_FAILED', message: 'SQL internal failure' });
    expect(error.serverMessage).toBeUndefined();
    expect(error.message).toBe('请求失败，请稍后重试');
  });
});

it('extracts the typed data from successful responses', () => {
  expect(
    unwrap({
      response: new Response(),
      data: { code: 'OK', message: '', trace_id: 't', data: [1] },
    }),
  ).toEqual([1]);
});
it('maps transport and business failures without displaying raw diagnostics', () => {
  expect(() => unwrap({ response: new Response(null, { status: 403 }), error: 'private' })).toThrow(
    '没有权限',
  );
  expect(() =>
    unwrap({
      response: new Response(),
      data: { code: 'AUTH_TOKEN_EXPIRED', message: 'private', trace_id: 't' },
    }),
  ).toThrow('请重新登录');
});
