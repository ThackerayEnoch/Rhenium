import createClient, { type ClientOptions } from 'openapi-fetch';
import type { paths } from './generated/schema';

export const API_BASE_URL = import.meta.env.VITE_API_BASE ?? '/api';

export interface ApiEnvelope<T> {
  code: string;
  message: string;
  data: T | null;
  trace_id: string;
}

export type ApiClientOptions = Pick<ClientOptions, 'baseUrl' | 'fetch'>;

export function createApiClient(options: ApiClientOptions = {}) {
  return createClient<paths>({
    ...options,
    baseUrl: options.baseUrl ?? import.meta.env.VITE_API_ORIGIN ?? '',
    credentials: 'include',
  });
}

export const apiClient = createApiClient();

export function checkHealth(baseUrl = import.meta.env.VITE_API_ORIGIN ?? ''): Promise<Response> {
  return fetch(baseUrl ? new URL('/health', baseUrl) : '/health', {
    credentials: 'include',
  });
}
