import { createMemoryHistory } from 'vue-router';
import type { CurrentUser } from '@/features/auth/session';

export const fixtureUser: CurrentUser = {
  id: 42,
  username: 'judge_user',
  nickname: '测试账户',
  password_initialized: true,
  created_at: '2026-12-01T00:00:00Z',
  updated_at: '2026-12-01T00:00:00Z',
  profile: {},
  stats: { ac_count: 0, solved_count: 0, submission_count: 0 },
  roles: [],
  perms: [],
};

export const disabledPolicy = {
  allow_register: false,
  allow_legacy_login: false,
  require_student_no: false,
};

export function ok(data: unknown = null) {
  return Response.json({ code: 'OK', message: 'OK', data });
}

export function rejected(status = 401, code = 'AUTH_UNAUTHORIZED') {
  return Response.json({ code, message: code }, { status });
}

export function at(path: string) {
  const history = createMemoryHistory();
  history.push(path);
  return history;
}

export function deferred<T>() {
  let resolve = (_value: T) => {};
  const promise = new Promise<T>((finish) => {
    resolve = finish;
  });
  return { promise, resolve };
}
