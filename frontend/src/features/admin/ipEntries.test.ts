import { expect, it } from 'vite-plus/test';
import { mergeIpEntries } from './ip';

it('appends unique entries in input order across ASCII and Chinese delimiters', () => {
  const existing = ['2001:db8::1/128', '2001:db8::2'];
  expect(mergeIpEntries(existing, '2001:db8::2,2001:db8::3；2001:db8::4\n2001:db8::3')).toEqual([
    '2001:db8::1/128',
    '2001:db8::2',
    '2001:db8::3',
    '2001:db8::4',
  ]);
  expect(existing).toEqual(['2001:db8::1/128', '2001:db8::2']);
});

it('keeps invalid nonempty tokens for atomic server validation and preserves intentional clearing', () => {
  expect(mergeIpEntries([], ' ， ; \n ')).toEqual([]);
  expect(mergeIpEntries(['192.0.2.10'], 'bad-ip,192.0.2.7/24')).toEqual([
    '192.0.2.10',
    'bad-ip',
    '192.0.2.7/24',
  ]);
});
