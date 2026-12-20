import type { components } from '@/api/generated/schema';

type ProblemUserStatus = components['schemas']['ProblemUserStatus'];

export const verdictColors = {
  AC: '#10b981',
  WA: '#f56c6c',
  TLE: '#000',
  MLE: '#000',
  RE: '#9c3dcd',
  CE: '#facc15',
} as const satisfies Record<ProblemUserStatus, string>;

const severities = {
  AC: 'success',
  WA: 'danger',
  TLE: 'contrast',
  MLE: 'contrast',
  RE: 'secondary',
  CE: 'warn',
} as const satisfies Record<ProblemUserStatus, string>;

export function attemptStatusTag(status: ProblemUserStatus) {
  return {
    value: status,
    severity: severities[status],
    style:
      status === 'AC' || status === 'WA'
        ? undefined
        : { backgroundColor: verdictColors[status], color: status === 'CE' ? '#1f2937' : '#fff' },
  };
}
