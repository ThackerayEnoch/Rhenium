import { describe, expect, it, vi } from 'vite-plus/test';
import { checkHealth, createApiClient } from './client';

function jsonResponse(body: unknown): Response {
  return new Response(JSON.stringify(body), {
    headers: { 'Content-Type': 'application/json' },
  });
}

describe('API client', () => {
  it('uses the configured origin, includes cookies, and parses API responses', async () => {
    const fetchStub = vi.fn(async (request: Request) => {
      expect(request.url).toBe('https://api.example.test/api/languages');
      expect(request.credentials).toBe('include');
      return jsonResponse({
        code: 'OK',
        message: 'success',
        data: [],
        trace_id: 'trace-1',
      });
    });
    const client = createApiClient({ baseUrl: 'https://api.example.test', fetch: fetchStub });

    const result = await client.GET('/api/languages');

    expect(result.data).toEqual({
      code: 'OK',
      message: 'success',
      data: [],
      trace_id: 'trace-1',
    });
    expect(fetchStub).toHaveBeenCalledTimes(1);
  });

  it('checks same-origin health with cookie credentials', async () => {
    const fetchStub = vi
      .spyOn(globalThis, 'fetch')
      .mockResolvedValue(
        jsonResponse({ code: 'OK', message: 'success', data: 'healthy', trace_id: 'trace-2' }),
      );

    const response = await checkHealth('https://api.example.test');

    const [requestUrl, requestOptions] = fetchStub.mock.calls[0] ?? [];
    expect(String(requestUrl)).toBe('https://api.example.test/health');
    expect(requestOptions).toEqual({ credentials: 'include' });
    expect(await response.json()).toMatchObject({ data: 'healthy' });
    fetchStub.mockRestore();
  });

  it('uses relative same-origin paths when no baseUrl is configured', async () => {
    const fetchStub = vi.fn(async (request: Request) => {
      expect(new URL(request.url, 'http://localhost').pathname).toBe('/api/languages');
      expect(request.credentials).toBe('include');
      return jsonResponse({ code: 'OK', message: 'success', data: [], trace_id: 'trace-3' });
    });
    const client = createApiClient({ fetch: fetchStub });
    const result = await client.GET('/api/languages');
    expect(result.data?.code).toBe('OK');

    const globalFetchStub = vi
      .spyOn(globalThis, 'fetch')
      .mockResolvedValue(
        jsonResponse({ code: 'OK', message: 'success', data: 'healthy', trace_id: 'trace-4' }),
      );
    await checkHealth('');
    expect(globalFetchStub).toHaveBeenCalledWith('/health', { credentials: 'include' });
    globalFetchStub.mockRestore();
  });
});
