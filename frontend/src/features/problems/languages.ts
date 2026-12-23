import type { Language } from '@/features/submissions/api';

export function defaultAllowedLanguageIds(languages: readonly Pick<Language, 'id' | 'name'>[]) {
  const defaults = languages.filter(({ name }) => name === 'C 11' || name === 'C++ 11');
  return (defaults.length ? defaults : languages).map(({ id }) => id);
}
