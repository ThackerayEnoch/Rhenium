import type { components } from '@/api/generated/schema';

export type BulkMode = components['schemas']['InitialPasswordMode'];
export type WorkbookMode = Exclude<BulkMode, 'MANUAL_PER_ROW'>;
export type GeneratorMode = Exclude<BulkMode, 'CUSTOM_UNIFORM'>;
export type BulkEntry = 'import' | 'generate';

const workbookModeLabels = {
  OWNER_DEFAULT: '固定初始密码',
  CUSTOM_UNIFORM: '自定义统一密码',
  RANDOM_ALPHANUMERIC_10: '逐人随机密码',
} satisfies Record<WorkbookMode, string>;

export const bulkModeLabels = {
  ...workbookModeLabels,
  MANUAL_PER_ROW: '手动输入',
} satisfies Record<BulkMode, string>;

export const generatorModeOptions = [
  { value: 'RANDOM_ALPHANUMERIC_10', label: '随机生成' },
  { value: 'OWNER_DEFAULT', label: '默认密码' },
  { value: 'MANUAL_PER_ROW', label: bulkModeLabels.MANUAL_PER_ROW },
] satisfies { value: GeneratorMode; label: string }[];

export const workbookModeOptions = [
  { value: 'RANDOM_ALPHANUMERIC_10', label: workbookModeLabels.RANDOM_ALPHANUMERIC_10 },
  { value: 'OWNER_DEFAULT', label: workbookModeLabels.OWNER_DEFAULT },
  { value: 'CUSTOM_UNIFORM', label: workbookModeLabels.CUSTOM_UNIFORM },
] satisfies { value: WorkbookMode; label: string }[];

const randomAlphabet = 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz23456789';

export function randomInitialPassword(): string {
  const source = globalThis.crypto;
  if (!source?.getRandomValues) throw new Error('浏览器无法安全生成随机密码。');
  const bound = 256 - (256 % randomAlphabet.length);
  const bytes = new Uint8Array(16);
  for (;;) {
    let candidate = '';
    while (candidate.length < 10) {
      source.getRandomValues(bytes);
      for (const byte of bytes) {
        if (byte < bound) candidate += randomAlphabet.charAt(byte % randomAlphabet.length);
        if (candidate.length === 10) break;
      }
    }
    if (/[A-Za-z]/.test(candidate) && /[2-9]/.test(candidate)) return candidate;
  }
}

function localFields(date: Date) {
  return [
    date.getFullYear(),
    date.getMonth() + 1,
    date.getDate(),
    date.getHours(),
    date.getMinutes(),
  ];
}

function fieldString(fields: number[]): string {
  const [year, month, day, hour, minute] = fields.map((part, index) =>
    String(part).padStart(index === 0 ? 4 : 2, '0'),
  );
  return `${year}-${month}-${day}T${hour}:${minute}`;
}

function readLocalMinute(value: string): Date | null {
  const parts = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})$/.exec(value);
  if (!parts) return null;
  const [year = 0, month = 0, day = 0, hour = 0, minute = 0] = parts.slice(1).map(Number);
  // Use calendar fields to select the earlier occurrence of an ambiguous minute.
  // The 400-year cycle avoids the Date constructor's special handling of 0–99.
  const resolved = new Date(year < 100 ? year + 400 : year, month - 1, day, hour, minute);
  if (year < 100) resolved.setFullYear(year);
  return fieldString(localFields(resolved)) === value ? resolved : null;
}

export function manualBulkExpiry(value: string, entry: BulkEntry): Date | null {
  if (!value && entry === 'import') return null;
  const resolved = readLocalMinute(entry === 'import' ? `${value}T00:00` : value);
  if (!resolved) throw new Error('此本地时间无效，请重新选择。');
  return resolved;
}

export function parseBulkPickerText(value: string, entry: BulkEntry): Date | null {
  const pattern =
    entry === 'import' ? /^\d{4}\/\d{2}\/\d{2}$/ : /^\d{4}\/\d{2}\/\d{2} \d{2}:\d{2}$/;
  if (value && !pattern.test(value)) throw new Error('此本地时间无效，请重新选择。');
  return manualBulkExpiry(value.replaceAll('/', '-').replace(' ', 'T'), entry);
}

export function formatBulkPickerText(date: Date, entry: BulkEntry): string {
  const wall = fieldString(localFields(date));
  return (entry === 'import' ? wall.slice(0, 10) : wall).replaceAll('-', '/').replace('T', ' ');
}

export function normalizePickerExpiry(date: Date, entry: BulkEntry): Date {
  const wall = fieldString(localFields(date));
  const resolved = manualBulkExpiry(entry === 'import' ? wall.slice(0, 10) : wall, entry);
  if (!resolved) throw new Error('此本地时间无效，请重新选择。');
  return resolved;
}

export function defaultBulkExpiry(entry: BulkEntry, now = new Date()) {
  const year = now.getFullYear();
  const month = now.getMonth();
  const day = now.getDate();
  const target =
    entry === 'import'
      ? Date.UTC(
          year + 4,
          month,
          Math.min(day, new Date(Date.UTC(year + 4, month + 1, 0)).getUTCDate()),
        )
      : Date.UTC(year, month, day + 1, now.getHours(), now.getMinutes());
  const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  // Keep wall-clock arithmetic independent of the browser's offset at the target.
  for (let offset = 0; offset <= 2 * 24 * 60; offset += 1) {
    const wall = new Date(target + offset * 60_000).toISOString().slice(0, 16);
    const resolved = readLocalMinute(wall);
    if (resolved) {
      return {
        input: entry === 'import' ? wall.slice(0, 10) : wall,
        date: resolved,
        adjusted: offset !== 0,
        zone,
      };
    }
  }
  throw new Error('无法确定本地默认到期时间。');
}

export function expiryLabel(date: Date | null, zone: string): string {
  if (!date) return '长期有效';
  const offset = -date.getTimezoneOffset();
  const hours = String(Math.floor(Math.abs(offset) / 60)).padStart(2, '0');
  const minutes = String(Math.abs(offset) % 60).padStart(2, '0');
  return `${fieldString(localFields(date)).replace('T', ' ')} ${zone} (UTC${offset < 0 ? '-' : '+'}${hours}:${minutes})`;
}
