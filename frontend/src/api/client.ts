import createClient, { type ClientOptions } from 'openapi-fetch';
import { inject, type InjectionKey } from 'vue';
import { APP_BASE_PREFIX, withAppBase } from '@/shared/appBase';
import type { components, paths } from './generated/schema';

export const API_BASE_URL = import.meta.env.VITE_API_BASE ?? withAppBase('/api');

export type ApiEnvelope<T> = {
  code: components['schemas']['ErrorCode'];
  message: string;
  trace_id: string;
  data?: T | null;
};

export type ApiClientOptions = Pick<ClientOptions, 'baseUrl' | 'fetch'>;

export function createApiClient(options: ApiClientOptions = {}) {
  return createClient<paths>({
    ...options,
    baseUrl: options.baseUrl ?? import.meta.env.VITE_API_ORIGIN ?? APP_BASE_PREFIX,
    credentials: 'include',
  });
}

export const apiClient = createApiClient();
export type ApiClient = ReturnType<typeof createApiClient>;
export const apiClientKey: InjectionKey<ApiClient> = Symbol('rhenium-api-client');

export function useApiClient(): ApiClient {
  return inject(apiClientKey, apiClient);
}

export function checkHealth(baseUrl = import.meta.env.VITE_API_ORIGIN ?? ''): Promise<Response> {
  return fetch(baseUrl ? new URL('/health', baseUrl) : withAppBase('/health'), {
    credentials: 'include',
  });
}
