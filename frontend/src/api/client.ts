// Placeholder client wired to `contracts/openapi.json` once `sync-contracts` generates `schema.d.ts`.
// Example after running `make sync-contracts`:
//   import createClient from 'openapi-fetch';
//   import type { paths } from './generated/schema';
//   export const apiClient = createClient<paths>({ baseUrl: '' });

export const API_BASE_URL = import.meta.env.VITE_API_BASE ?? '/api';

export interface ApiEnvelope<T> {
  code: string;
  message: string;
  data: T | null;
  trace_id: string;
}
