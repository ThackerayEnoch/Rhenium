import { onScopeDispose, ref } from 'vue';
import type { ContestRow } from '@/features/contests/api';

export function sequenceLabel(zeroBased: number) {
  let label = '';
  for (let n = zeroBased + 1; n > 0; n = Math.floor((n - 1) / 26)) {
    label = String.fromCharCode(65 + ((n - 1) % 26)) + label;
  }
  return label;
}

export function useDisplayClock() {
  const now = ref(Date.now());
  const timer = setInterval(() => {
    now.value = Date.now();
  }, 1000);
  onScopeDispose(() => clearInterval(timer));
  return now;
}

export function duration(milliseconds: number) {
  const seconds = Math.max(0, Math.floor(milliseconds / 1000));
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  if (hours > 0) return `${hours} 小时 ${minutes} 分钟`;
  if (minutes > 0) return `${minutes} 分钟 ${seconds % 60} 秒`;
  return `${seconds} 秒`;
}

export function contestTime(contest: ContestRow, now: number, receivedAt: number) {
  return Date.parse(contest.server_time) + now - receivedAt;
}

export function completionPercentage({ solved_count, problem_count }: ContestRow) {
  return problem_count > 0 ? Number(((solved_count / problem_count) * 100).toFixed(2)) : 0;
}

export function completionColor(percentage: number) {
  if (percentage < 40) return 'progress-20';
  if (percentage < 60) return 'progress-40';
  if (percentage < 80) return 'progress-60';
  return 'progress-80';
}

export function formatDate(value: string) {
  return new Date(value).toLocaleString('zh-CN', {
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  });
}

export function formatContestTime(value: string) {
  return new Date(value).toLocaleString('sv-SE', {
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  });
}

export const accessLabel = { public: '公开', protected: '保护', private: '私有' } as const;
export const accessClass = {
  public: 'text-blue-500',
  protected: 'text-yellow-500',
  private: 'text-red-500',
} as const;

export function phaseLabel(contest: ContestRow, current: number) {
  const start = Date.parse(contest.start_time);
  const end = Date.parse(contest.end_time);
  if (current >= end) return { text: '已结束', color: 'bg-gray-500 text-white' };
  if (current < start) {
    const wait = start - current;
    return {
      text: wait < 86400000 ? `${duration(wait)}后开始` : '未开始',
      color: 'bg-green-500 text-white',
    };
  }
  const remaining = end - current;
  return remaining < 86400000
    ? { text: `剩余${duration(remaining)}`, color: 'bg-red-500 text-white' }
    : { text: '进行中', color: 'bg-blue-500 text-white' };
}
