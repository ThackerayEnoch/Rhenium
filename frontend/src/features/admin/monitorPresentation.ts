export const unavailable = '不可用';

export function quantity(value: number | null | undefined, unit = ''): string {
  return typeof value === 'number' && Number.isFinite(value)
    ? [value.toLocaleString('zh-CN'), unit].filter(Boolean).join(' ')
    : unavailable;
}

export function capacity(bytes: number | null | undefined): string {
  if (bytes == null || !Number.isFinite(bytes)) return unavailable;
  if (bytes === 0) return '0 B';
  if (bytes < 1024) return quantity(bytes, 'B');
  const mib = bytes / 1024 ** 2;
  if (mib < 1) return quantity(bytes / 1024, 'KiB');
  return quantity(mib, 'MiB');
}

export function duration(seconds: number | null | undefined): string {
  if (seconds == null || !Number.isFinite(seconds)) return unavailable;
  if (seconds < 60) return quantity(seconds, '秒');
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} 分 ${seconds % 60} 秒`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} 小时 ${minutes % 60} 分`;
  return `${Math.floor(hours / 24)} 天 ${hours % 24} 小时`;
}

export function timeLabel(value: string | number): string {
  const date = new Date(value);
  if (!Number.isFinite(+date)) return unavailable;
  return date.toLocaleString('zh-CN', { hour12: false });
}

export function acceptanceRate(submissions?: number | null, accepted?: number | null): string {
  if (
    submissions == null ||
    accepted == null ||
    !Number.isFinite(submissions) ||
    !Number.isFinite(accepted)
  )
    return unavailable;
  return `${(submissions === 0 ? 0 : (100 * accepted) / submissions).toFixed(1)}%`;
}
