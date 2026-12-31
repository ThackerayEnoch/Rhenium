import { afterAll, afterEach, expect, it, vi } from 'vite-plus/test';
import type { AdminUser } from './api';
import {
  bulkResultAccounts,
  excelAccountText,
  randomResultLifetime,
  useBulkUserResult,
} from './bulkUserResult';

const fetchResponse = vi.hoisted(() => {
  const mock = vi.fn<(request: Request) => Promise<Response>>();
  vi.stubGlobal('fetch', mock);
  return mock;
});
afterEach(() => {
  fetchResponse.mockReset();
  vi.useRealTimers();
  vi.restoreAllMocks();
});
afterAll(() => vi.unstubAllGlobals());

const user: AdminUser = {
  id: 1,
  username: 'fixture_first',
  nickname: '=1+1',
  email: 'fixture@example.invalid',
  profile: { real_name: '内联夹具' },
  roles: [],
  max_role_rank: 0,
  can_update: true,
  password_initialized: false,
  is_disabled: false,
  updated_at: '2025-04-02T12:00:00Z',
  created_at: '2025-04-02T12:00:00Z',
};
const second = { ...user, id: 2, username: 'fixture_second', password_initialized: true };
const usernames = [user.username, second.username];
const payload = { created_count: 2, items: [{ user: second }, { user }] };

it('matches reordered confirmations and exports only the approved projection', () => {
  expect(bulkResultAccounts(usernames, payload)).toEqual([
    {
      id: 1,
      username: user.username,
      nickname: user.nickname,
      expire_at: null,
      need_change_password: true,
    },
    {
      id: 2,
      username: second.username,
      nickname: second.nickname,
      expire_at: null,
      need_change_password: false,
    },
  ]);
});

it('rejects unequal counts, duplicate IDs and usernames outside the submitted identities', () => {
  expect(bulkResultAccounts(usernames, { ...payload, created_count: 1 })).toBeNull();
  expect(
    bulkResultAccounts(usernames, {
      ...payload,
      items: [{ user }, { user: { ...second, id: user.id } }],
    }),
  ).toBeNull();
  expect(
    bulkResultAccounts(usernames, {
      ...payload,
      items: [{ user }, { user: { ...second, username: 'fixture_unknown' } }],
    }),
  ).toBeNull();
});

it.each(['=1+1', ' +1', '-3', '@SUM(A1)', '\tplain', '\rplain', '\nplain'])(
  'escapes formula prefixes and spreadsheet control characters (%#)',
  (value) => expect(excelAccountText(value)).toBe(`'${value}`),
);

const actor = {
  id: 19,
  username: 'operator',
  nickname: '操作员',
  roles: [],
  perms: ['user:create'],
  password_initialized: true,
};

it('expires random delivery after five minutes without discarding confirmed account metadata', () => {
  vi.useFakeTimers();
  const result = useBulkUserResult(() => actor);
  result.rememberRandom(user.username, 'Synthetic2A');
  result.rememberRandom(second.username, 'Synthetic3B');
  expect(result.complete(usernames, payload)).toBe(true);
  expect(result.randomAvailable.value).toBe(true);
  vi.advanceTimersByTime(randomResultLifetime - 1);
  expect(result.randomAvailable.value).toBe(true);
  vi.advanceTimersByTime(1);
  expect(result.randomAvailable.value).toBe(false);
  expect(result.accounts.value).toEqual(bulkResultAccounts(usernames, payload));
  expect(fetchResponse).not.toHaveBeenCalled();
});

it('rechecks authorizations on ordinary delivery and clears both kinds of result on revocation', async () => {
  const result = useBulkUserResult(() => actor);
  result.rememberRandom(user.username, 'Synthetic2A');
  result.rememberRandom(second.username, 'Synthetic3B');
  expect(result.complete(usernames, payload)).toBe(true);
  fetchResponse.mockResolvedValueOnce(Response.json({ code: 'OK', data: { ...actor, perms: [] } }));
  await result.deliver('json');
  const request = fetchResponse.mock.calls[0]?.[0];
  expect(request && new URL(request.url).pathname).toBe('/api/users/me');
  expect(request?.cache).toBe('no-store');
  expect(result.accounts.value).toBeUndefined();
  expect(result.randomAvailable.value).toBe(false);
  expect(result.error.value).toBe('当前会话没有权限交付此批次。');
});

it('accumulates confirmed chunks, starts 5-minute TTL on partial halt, and clears random credentials on single download', async () => {
  vi.useFakeTimers();
  const createObjectURL = vi.fn(() => 'blob:confirmed');
  const revokeObjectURL = vi.fn();
  vi.stubGlobal('URL', Object.assign(URL, { createObjectURL, revokeObjectURL }));
  const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});

  const result = useBulkUserResult(() => actor);
  expect(result.beginRun(actor, true)).toBe(true);
  const chunk1 = result.appendChunk(
    [user.username],
    { created_count: 1, items: [{ user }] },
    new Map([[user.username, 'Synthetic2A']]),
  );
  expect(chunk1).toHaveLength(1);
  // Random download stays unavailable until finalizeRun() marks full completion or partial halt
  expect(result.randomAvailable.value).toBe(false);

  // Duplicate ID on a later chunk is rejected without wiping chunk 1
  expect(
    result.appendChunk(
      [second.username],
      { created_count: 1, items: [{ user: { ...second, id: user.id } }] },
      new Map([[second.username, 'Synthetic3B']]),
    ),
  ).toBeNull();

  // Partial halt starts the 5-minute TTL
  result.finalizeRun();
  expect(result.randomAvailable.value).toBe(true);
  expect(result.accounts.value).toHaveLength(1);

  fetchResponse.mockResolvedValueOnce(Response.json({ code: 'OK', data: actor }));
  await result.deliver('random');
  expect(clickSpy).toHaveBeenCalledTimes(1);
  // Sensitive credentials cleared immediately upon download start (single-use)
  expect(result.randomAvailable.value).toBe(false);
  expect(result.accounts.value).toHaveLength(1);
});

it('blocks confirmed sensitive download if actor switches or TTL expires during async /api/users/me wait', async () => {
  vi.useFakeTimers();
  let current = actor;
  const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});

  const result = useBulkUserResult(() => current);
  result.rememberRandom(user.username, 'Synthetic2A');
  result.rememberRandom(second.username, 'Synthetic3B');
  expect(result.complete(usernames, payload)).toBe(true);

  let resolveMe!: (response: Response) => void;
  fetchResponse.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        resolveMe = resolve;
      }),
  );

  const pending = result.deliver('random');
  await vi.waitFor(() => expect(fetchResponse).toHaveBeenCalledTimes(1));
  // Actor switches while /api/users/me is in flight
  current = { ...actor, id: 99, username: 'other_admin' };
  resolveMe(Response.json({ code: 'OK', data: actor }));
  await pending;

  expect(clickSpy).not.toHaveBeenCalled();
  expect(result.accounts.value).toBeUndefined();
  expect(result.randomAvailable.value).toBe(false);
});
