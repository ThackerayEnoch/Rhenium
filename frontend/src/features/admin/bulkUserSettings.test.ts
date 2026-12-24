import { afterEach, expect, it, vi } from 'vite-plus/test';
import {
  defaultBulkExpiry,
  generatorModeOptions,
  manualBulkExpiry,
  normalizePickerExpiry,
  parseBulkPickerText,
  randomInitialPassword,
  workbookModeOptions,
} from './bulkUserSettings';

afterEach(() => {
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
});

it('uses calendar rather than elapsed days and clamps a non-leap target year', () => {
  const clock = new Date(2096, 1, 29, 23, 58, 47);
  expect(defaultBulkExpiry('import', clock).input).toBe('2100-02-28');
  expect(defaultBulkExpiry('generate', clock).input).toBe('2096-03-01T23:58');
  expect(defaultBulkExpiry('generate', clock).date?.getSeconds()).toBe(0);
});

it('validates manual date-only input and explicit clearing', () => {
  expect(manualBulkExpiry('', 'import')).toBeNull();
  expect(() => manualBulkExpiry('2100-02-29', 'import')).toThrow();
  expect(() => manualBulkExpiry('2026-12-22T25:01', 'generate')).toThrow();
});

it('requires complete picker text and normalizes the selected local fields', () => {
  expect(parseBulkPickerText('', 'import')).toBeNull();
  expect(() => parseBulkPickerText('', 'generate')).toThrow();
  expect(() => parseBulkPickerText('2100/02/29', 'import')).toThrow();
  expect(() => parseBulkPickerText('2096/02/2', 'import')).toThrow();
  expect(() => parseBulkPickerText('2096/02/29 7:00', 'generate')).toThrow();
  expect(parseBulkPickerText('2096/02/29', 'import')).toEqual(new Date(2096, 1, 29));
  const date = new Date(2096, 1, 29, 19, 48, 57, 426);
  expect(normalizePickerExpiry(date, 'import')).toEqual(new Date(2096, 1, 29));
  expect(normalizePickerExpiry(date, 'generate')).toEqual(new Date(2096, 1, 29, 19, 48));
});

it('advances a missing default minute, rejects a typed gap and picks the earlier repeated minute', () => {
  vi.stubEnv('TZ', 'America/New_York');
  expect(defaultBulkExpiry('generate', new Date(2026, 2, 7, 2, 30))).toMatchObject({
    date: new Date('2026-03-08T07:00:00.000Z'),
    adjusted: true,
  });
  expect(() => parseBulkPickerText('2026/03/08 02:30', 'generate')).toThrow();
  const early = new Date('2026-11-01T05:30:00.000Z');
  expect(parseBulkPickerText('2026/11/01 01:30', 'generate')).toEqual(early);
  expect(normalizePickerExpiry(new Date('2026-11-01T06:30:42.123Z'), 'generate')).toEqual(early);
});

it('supplies exactly ten permitted random characters with both categories', () => {
  for (let index = 0; index < 128; index += 1) {
    const value = randomInitialPassword();
    expect(
      value.length === 10 &&
        /^[A-Za-z2-9]+$/.test(value) &&
        /[A-Za-z]/.test(value) &&
        /[2-9]/.test(value) &&
        !/[0Oo1Il]/.test(value),
    ).toBe(true);
  }
});

it('refuses to generate when the secure source is missing', () => {
  vi.stubGlobal('crypto', undefined);
  expect(() => randomInitialPassword()).toThrow('安全生成');
});

it('reserves the per-row password mode for the account generator', () => {
  expect(generatorModeOptions.map(({ value }) => value)).toEqual([
    'RANDOM_ALPHANUMERIC_10',
    'OWNER_DEFAULT',
    'MANUAL_PER_ROW',
  ]);
  expect(workbookModeOptions.map(({ value }) => value)).toEqual([
    'RANDOM_ALPHANUMERIC_10',
    'OWNER_DEFAULT',
    'CUSTOM_UNIFORM',
  ]);
});
