import { afterEach, describe, expect, it, vi } from 'vite-plus/test';
import {
  getMonitorError,
  getMonitorOverview,
  listMonitorErrors,
  listOperationLogs,
  listStuckSubmissions,
} from './monitorApi';

const mockApi = vi.hoisted(() => ({
  GET: vi.fn<(...args: unknown[]) => Promise<unknown>>(),
}));

vi.mock('@/api/client', () => ({ apiClient: mockApi }));

function result(data: unknown, status = 200, code = 'OK') {
  return {
    response: new Response(null, { status }),
    data: { code, message: code, trace_id: 'monitor-test', data },
  };
}

afterEach(() => {
  mockApi.GET.mockReset();
});

describe('monitor API operations', () => {
  it('passes the selected timezone to the overview operation', async () => {
    mockApi.GET.mockResolvedValue(result({ summary: { stuck_count: 4 } }));

    const overview = await getMonitorOverview(480);

    expect(mockApi.GET).toHaveBeenCalledWith('/api/admin/monitor/overview', {
      params: { query: { tz_offset_mins: 480 } },
    });
    expect(overview.summary.stuck_count).toBe(4);
  });

  it('maps cursor and filters to the error-log query and preserves server errors', async () => {
    mockApi.GET.mockResolvedValue(result(null, 403, 'PERM_FORBIDDEN'));

    await expect(listMonitorErrors({ cursor: 81, size: 50, level: 'ERROR' })).rejects.toMatchObject(
      {
        status: 403,
        code: 'PERM_FORBIDDEN',
      },
    );
    expect(mockApi.GET).toHaveBeenCalledWith('/api/admin/monitor/errors', {
      params: { query: { cursor: 81, size: 50, level: 'ERROR' } },
    });
  });

  it('loads only the default read-only stuck submission sample', async () => {
    mockApi.GET.mockResolvedValue(result([{ id: 42, status: 7, stuck_secs: 540 }]));

    await expect(listStuckSubmissions()).resolves.toEqual([{ id: 42, status: 7, stuck_secs: 540 }]);
    expect(mockApi.GET).toHaveBeenCalledWith('/api/admin/monitor/stuck-submissions', {
      params: { query: { threshold_secs: 300, limit: 50 } },
    });
  });

  it('loads one error detail and the initial operation-history page', async () => {
    mockApi.GET.mockResolvedValueOnce(
      result({ id: 41, context: { request_id: 'trace-1' } }),
    ).mockResolvedValueOnce(result({ items: [], has_more: false }));

    await getMonitorError(41);
    await listOperationLogs({ size: 50 });

    expect(mockApi.GET).toHaveBeenNthCalledWith(1, '/api/admin/monitor/errors/{id}', {
      params: { path: { id: 41 } },
    });
    expect(mockApi.GET).toHaveBeenNthCalledWith(2, '/api/admin/monitor/operation-logs', {
      params: { query: { size: 50 } },
    });
  });
});
