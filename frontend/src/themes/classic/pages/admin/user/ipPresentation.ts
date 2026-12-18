import type { IpMode, IpScope } from '@/features/admin/ip';

const modes = { ALLOW_ALL: '放行', DENY_ALL: '禁止', WHITELIST: '白名单' };
const scopes = { ALL: '不限', PRIVATE_ONLY: '仅内网', PUBLIC_ONLY: '仅公网' };

export const policyOptions = Object.entries(modes).map(([value, label]) => ({ value, label }));
export const accessAreaOptions = Object.entries(scopes).map(([value, label]) => ({ value, label }));

export const getIpModeLabel = (mode: IpMode) => modes[mode];
export const getIpScopeLabel = (scope: IpScope) => scopes[scope];
export const getPolicySeverity = (mode: IpMode) =>
  mode === 'ALLOW_ALL' ? 'success' : mode === 'DENY_ALL' ? 'danger' : 'info';
export const getAreaSeverity = (scope: IpScope) => (scope === 'ALL' ? 'secondary' : 'info');
