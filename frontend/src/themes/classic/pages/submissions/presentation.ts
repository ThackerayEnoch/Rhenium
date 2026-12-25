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
  if (value < 1024 * 1024) return `${Number((value / 1024).toFixed(2))} KiB`;
  return `${Number((value / (1024 * 1024)).toFixed(2))} MiB`;
}

export function formatTimeAgo(value: string) {
  const time = Date.parse(value);
  if (Number.isNaN(time)) return '—';
  const minutes = Math.max(0, Math.floor((Date.now() - time) / 60_000));
  if (minutes < 60) return `${minutes}分钟前`;
  if (minutes < 1440) return `${Math.floor(minutes / 60)}小时前`;
  return `${Math.floor(minutes / 1440)}天前`;
}
