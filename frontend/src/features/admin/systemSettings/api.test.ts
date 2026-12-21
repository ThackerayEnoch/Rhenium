import { afterEach, expect, it, vi } from 'vite-plus/test';
import { saveSetting } from './api';

const client = vi.hoisted(() => ({ PUT: vi.fn() }));
vi.mock('@/api/client', () => ({ apiClient: client }));
const revision = '9007199254740997';
const value = { site_name: '站点', subtitle: null, footer: null };

function response(data: unknown, status = 200, code = 'OK') {
  return {
    response: new Response(null, { status }),
    data: { code, message: code, trace_id: 'fixture', data },
  };
}
afterEach(() => client.PUT.mockReset());

it('keeps the server revision a string and distinguishes the two success responses', async () => {
  const row = {
    key: 'site.basic',
    revision,
    value,
    is_public: true,
    updated_at: '2026-12-21T04:00:00Z',
  };
  client.PUT.mockResolvedValueOnce(response(row)).mockResolvedValueOnce(response({ key: row.key }));

  await expect(saveSetting('site.basic', value, revision)).resolves.toEqual({ kind: 'row', row });
  await expect(saveSetting('site.basic', value, revision)).resolves.toEqual({
    kind: 'receipt',
    key: row.key,
  });
  expect(client.PUT).toHaveBeenNthCalledWith(1, '/api/admin/system-configs/{key}', {
    params: { path: { key: row.key } },
    body: { value, expected_revision: revision },
  });
});

it('surfaces stale-version failure without a second write', async () => {
  client.PUT.mockResolvedValue(response(null, 409, 'CONFIG_REVISION_CONFLICT'));
  await expect(saveSetting('site.basic', value, revision)).rejects.toMatchObject({
    status: 409,
    code: 'CONFIG_REVISION_CONFLICT',
  });
  expect(client.PUT).toHaveBeenCalledTimes(1);
});
