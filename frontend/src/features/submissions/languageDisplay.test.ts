import { expect, it } from 'vite-plus/test';
import { formatLanguageName } from './languageDisplay';

it.each([
  ['C++ 11', 'C++'],
  ['C++ 11 With O2', 'C++ With O2'],
  ['C 11', 'C'],
  ['C 11 With O2', 'C With O2'],
])('displays %s as %s', (name, label) => {
  expect(formatLanguageName(name)).toBe(label);
});

it.each([
  'C++ 17',
  'C++ 17 With O2',
  'C++ 20',
  'C++ 20 With O2',
  'Python 3',
  'Java 17',
  'Rust',
  'Go',
  'C++ 11 (Legacy)',
  'Unknown',
  ' C++ 11',
  'c 11',
  'toString',
])('preserves the unmapped name %s verbatim', (name) => {
  expect(formatLanguageName(name)).toBe(name);
});
