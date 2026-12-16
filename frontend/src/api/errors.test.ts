import { expect, it } from 'vite-plus/test';
import { unwrap } from './errors';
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
