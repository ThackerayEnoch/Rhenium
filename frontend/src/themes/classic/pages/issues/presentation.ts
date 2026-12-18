import type { Issue } from '@/features/issues/api';

export const statusOptions = [
  { label: '已提交', value: 0, severity: 'info' },
  { label: '待解决', value: 1, severity: 'warn' },
  { label: '解决中', value: 2, severity: 'secondary' },
  { label: '已解决', value: 3, severity: 'success' },
  { label: '已关闭', value: 4, severity: 'danger' },
] as const;

export const priorityOptions = [
  { label: '低', value: 0 },
  { label: '中', value: 1 },
  { label: '高', value: 2 },
];

export function authorName(issue: Issue) {
  return issue.author.nickname || issue.author.username || '';
}

export function formatDate(value: string) {
  return new Intl.DateTimeFormat('sv-SE', {
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
  }).format(new Date(value));
}
