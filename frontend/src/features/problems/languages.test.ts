import { expect, it } from 'vite-plus/test';
import { defaultAllowedLanguageIds } from './languages';

it('selects canonical names in catalog order and falls back to the enabled catalog', () => {
  const others = [
    { id: 7, name: 'C 11 With O2' },
    { id: 8, name: 'C++ 17' },
  ];
  expect(
    defaultAllowedLanguageIds([{ id: 2, name: 'C++ 11' }, ...others, { id: 1, name: 'C 11' }]),
  ).toEqual([2, 1]);
  expect(defaultAllowedLanguageIds(others)).toEqual([7, 8]);
  expect(defaultAllowedLanguageIds([])).toEqual([]);
});
