import { onMounted } from 'vue';
import {
  getMonitorError,
  getMonitorOverview,
  getSystemHealth,
  listMonitorErrors,
  listOperationLogs,
} from './monitorApi';
import { useAdminQuery } from './requests';

export function useAdminDashboard() {
  const tzOffsetMins = -new Date().getTimezoneOffset();
  const overview = useAdminQuery(() => getMonitorOverview(tzOffsetMins));
  const system = useAdminQuery(getSystemHealth);
  const errors = useAdminQuery(() => listMonitorErrors({ size: 50 }));
  const operations = useAdminQuery(() => listOperationLogs({ size: 50 }));

  onMounted(() => {
    void overview.load();
    void system.load();
    void errors.load();
    void operations.load();
  });

  return { overview, system, errors, operations, getError: getMonitorError };
}
