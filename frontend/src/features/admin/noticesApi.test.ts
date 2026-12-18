import { afterEach, describe, expect, it, vi } from 'vite-plus/test';
import { createAdminNotice, listAdminNotices, updateAdminNotice } from './noticesApi';

const mockApi = vi.hoisted(() => ({
  GET: vi.fn<(...args: unknown[]) => Promise<unknown>>(),
  POST: vi.fn<(...args: unknown[]) => Promise<unknown>>(),
  PUT: vi.fn<(...args: unknown[]) => Promise<unknown>>(),
}));

vi.mock('@/api/client', () => ({ apiClient: mockApi }));

function result(data: unknown, status = 200, code = 'OK') {
  return {
    response: new Response(null, { status }),
    data: { code, message: code, trace_id: 'notice-test', data },
  };
}

afterEach(() => {
  mockApi.GET.mockReset();
  mockApi.POST.mockReset();
  mockApi.PUT.mockReset();
});

describe('notice API operations', () => {
  it('uses the requested server page and page size', async () => {
    mockApi.GET.mockResolvedValue(result({ items: [], total: 0, page: 3, page_size: 10 }));

    await listAdminNotices(3, 10);

    expect(mockApi.GET).toHaveBeenCalledWith('/api/admin/notices', {
      params: { query: { page: 3, page_size: 10 } },
    });
  });

  it('creates with the title and content while the server supplies visibility defaults', async () => {
    mockApi.POST.mockResolvedValue(result({ id: 9 }));

    await createAdminNotice({ title: '维护公告', content: '正文' });

    expect(mockApi.POST).toHaveBeenCalledWith('/api/admin/notices', {
      body: { title: '维护公告', content: '正文' },
    });
  });

  it('updates content without sending pin or visibility fields', async () => {
    mockApi.PUT.mockResolvedValue(result({ id: 9 }));

    await updateAdminNotice(9, { title: '新标题', content: '新正文' });

    expect(mockApi.PUT).toHaveBeenCalledWith('/api/admin/notices/{id}', {
      params: { path: { id: 9 } },
      body: { title: '新标题', content: '新正文' },
    });
  });

  it('preserves a rejected server write as an API error', async () => {
    mockApi.POST.mockResolvedValue(result(null, 409, 'NOTICE_ALREADY_EXISTS'));

    await expect(createAdminNotice({ title: '重复标题', content: '正文' })).rejects.toMatchObject({
      status: 409,
      code: 'NOTICE_ALREADY_EXISTS',
    });
  });
});
