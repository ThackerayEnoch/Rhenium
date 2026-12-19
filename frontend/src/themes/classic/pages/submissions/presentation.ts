import type { JudgeStatus } from '@/features/submissions/api';

export const statusMap: Record<JudgeStatus, string> = {
  [-4]: 'Cancelled',
  6: 'Compiling',
  7: 'Judging',
  [-2]: 'Compile Error',
  [-3]: 'Presentation Error',
  [-1]: 'Wrong Answer',
  0: 'Accepted',
  1: 'Time Limit Exceeded',
  2: 'Memory Limit Exceeded',
  3: 'Runtime Error',
  4: 'System Error',
  5: 'Pending',
  10: 'Submitted Failed',
};

export const statusMapMin: Record<JudgeStatus, string> = {
  [-4]: 'Cancelled',
  10: 'Failed',
  6: 'Compiling',
  7: 'Judging',
  [-2]: 'CE',
  [-3]: 'PE',
  [-1]: 'WA',
  0: 'AC',
  1: 'TLE',
  2: 'MLE',
  3: 'RE',
  4: 'SE',
  5: 'Pending',
};

export const testcaseClassMap: Record<JudgeStatus, string> = {
  [-4]: 'bg-gray-500',
  10: 'bg-gray-500',
  6: 'bg-blue-500', // 编译中
  7: 'bg-blue-500', // 判题中
  [-2]: 'bg-yellow-500', // 编译错误
  [-3]: 'bg-amber-500', // 格式错误
  [-1]: 'wa-color', // 答案错误
  0: 'bg-green-500', // 全部通过
  1: 'tle-color', // 超时
  2: 'tle-color', // 内存溢出
  3: 're-color', // 运行错误
  4: 'bg-gray-500', // 系统错误
  5: 'bg-blue-500', // 等待判题
};

export const statusClassMap: Record<JudgeStatus, string> = {
  [-4]: 'bg-gray-500 text-white',
  6: 'bg-blue-500 text-white',
  7: 'bg-blue-500 text-white',
  [-2]: 'bg-yellow-500 text-white',
  [-3]: 'bg-yellow-500 text-white',
  [-1]: 'wa-color text-white',
  0: 'bg-green-500 text-white',
  1: 'tle-color text-white',
  2: 'tle-color text-white',
  3: 're-color text-white',
  4: 'bg-yellow-500 text-white',
  5: 'bg-blue-500 text-white',
  10: 'bg-yellow-500 text-white',
};

export function formatMemory(value: number) {
  if (value < 1024) return `${value} KiB`;
  return `${(value / 1024).toFixed(value % 1024 ? 2 : 0)} MiB`;
}

export function formatLength(value: number) {
  if (value < 1024) return `${value} B`;
  return `${(value / 1024).toFixed(value % 1024 ? 2 : 0)} KiB`;
}

export function formatTimeAgo(value: string) {
  const seconds = Math.floor((Date.now() - Date.parse(value)) / 1000);
  if (seconds < 60) return `${seconds}秒前`;
  if (seconds < 3600) return `${Math.floor(seconds / 60)}分钟前`;
  if (seconds < 86400) return `${Math.floor(seconds / 3600)}小时前`;
  if (seconds < 31536000) return `${Math.floor(seconds / 86400)}天前`;
  return `${Math.floor(seconds / 31536000)}年前`;
}

const dateTimeFormatter = new Intl.DateTimeFormat('sv-SE', {
  year: 'numeric',
  month: '2-digit',
  day: '2-digit',
  hour: '2-digit',
  minute: '2-digit',
  hourCycle: 'h23',
});

export function formatDateTime(value: string) {
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? '—' : dateTimeFormatter.format(date);
}
