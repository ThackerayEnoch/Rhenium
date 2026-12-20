import { afterEach, expect, it, vi } from 'vite-plus/test';
import { formatTimeAgo } from './presentation';

afterEach(() => vi.useRealTimers());

it.each([
  ['2026-01-03T11:55:00Z', '5分钟前'],
  ['2026-01-03T11:00:00Z', '1小时前'],
  ['2026-01-03T07:00:00Z', '5小时前'],
  ['2026-01-02T12:00:00Z', '1天前'],
  ['2026-01-01T12:00:00Z', '2天前'],
])('formats %s as %s', (date, label) => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date('2026-01-03T12:00:00Z'));
  expect(formatTimeAgo(date)).toBe(label);
});
