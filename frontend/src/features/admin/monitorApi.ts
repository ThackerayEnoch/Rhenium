import { apiClient, type ApiClient } from '@/api/client';
import { unwrap } from '@/api/errors';
import type { components, operations } from '@/api/generated/schema';

type Schemas = components['schemas'];
export type MonitorOverview = Schemas['MonitorOverviewDto'];
export type SystemHealth = Schemas['SystemHealthDto'];
export type ErrorSummary = Schemas['SystemErrorLogSummaryDto'];
export type ErrorDetail = Schemas['SystemErrorLogDetailDto'];
export type OperationLog = Schemas['OperationLogDto'];
export type MonitorErrorQuery = NonNullable<
  operations['monitor_list_errors']['parameters']['query']
>;
export type OperationLogQuery = NonNullable<
  operations['monitor_operation_logs']['parameters']['query']
>;

function required<T>(data: T | null | undefined): T {
  if (data == null) throw new Error('API response did not include data');
  return data;
}

export async function getMonitorOverview(tzOffsetMins: number, client: ApiClient = apiClient) {
  return required(
    unwrap(
      await client.GET('/api/admin/monitor/overview', {
        params: { query: { tz_offset_mins: tzOffsetMins } },
      }),
    ),
  );
}

export async function getSystemHealth(client: ApiClient = apiClient) {
  return required(unwrap(await client.GET('/api/admin/monitor/system')));
}

export async function listMonitorErrors(query: MonitorErrorQuery, client: ApiClient = apiClient) {
  return required(unwrap(await client.GET('/api/admin/monitor/errors', { params: { query } })));
}

export async function getMonitorError(id: number, client: ApiClient = apiClient) {
  return required(
    unwrap(
      await client.GET('/api/admin/monitor/errors/{id}', {
        params: { path: { id } },
      }),
    ),
  );
}

export async function resolveMonitorError(
  id: number,
  isResolved: boolean,
  client: ApiClient = apiClient,
) {
  return required(
    unwrap(
      await client.PATCH('/api/admin/monitor/errors/{id}/resolve', {
        params: { path: { id } },
        body: { is_resolved: isResolved },
      }),
    ),
  );
}

export async function listOperationLogs(query: OperationLogQuery, client: ApiClient = apiClient) {
  return required(
    unwrap(await client.GET('/api/admin/monitor/operation-logs', { params: { query } })),
  );
}

export type StuckSubmission = Schemas['StuckSubmissionDto'];

export async function listStuckSubmissions(
  clientOrThreshold: ApiClient | number = apiClient,
  maybeClient?: ApiClient,
) {
  const threshold_secs = typeof clientOrThreshold === 'number' ? clientOrThreshold : 300;
  const client =
    typeof clientOrThreshold === 'number' ? (maybeClient ?? apiClient) : clientOrThreshold;
  return required(
    unwrap(
      await client.GET('/api/admin/monitor/stuck-submissions', {
        params: { query: { threshold_secs, limit: 50 } },
      }),
    ),
  );
}
