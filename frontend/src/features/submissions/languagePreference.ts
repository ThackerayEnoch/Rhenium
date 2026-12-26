const STORAGE_KEY = 'rhenium:preferred-submission-language';

export interface PreferredLanguage {
  id: number;
  name: string;
}

function storage(): Storage | undefined {
  try {
    return typeof window !== 'undefined' ? window.localStorage : undefined;
  } catch {
    return undefined;
  }
}

export function readPreferredLanguage(): PreferredLanguage | undefined {
  const store = storage();
  if (!store) return undefined;
  try {
    const raw = store.getItem(STORAGE_KEY);
    if (!raw) return undefined;
    const parsed: unknown = JSON.parse(raw);
    if (
      typeof parsed === 'object' &&
      parsed !== null &&
      typeof (parsed as { id?: unknown }).id === 'number' &&
      Number.isInteger((parsed as { id: number }).id) &&
      typeof (parsed as { name?: unknown }).name === 'string' &&
      (parsed as { name: string }).name.trim().length > 0
    ) {
      return {
        id: (parsed as { id: number }).id,
        name: (parsed as { name: string }).name,
      };
    }
  } catch {
    // Ignore malformed or inaccessible browser storage entries.
  }
  return undefined;
}

export function savePreferredLanguage(language: PreferredLanguage): void {
  const store = storage();
  if (!store) return;
  try {
    store.setItem(STORAGE_KEY, JSON.stringify({ id: language.id, name: language.name }));
  } catch {
    // Ignore storage quota or private browsing errors.
  }
}

export function clearPreferredLanguage(): void {
  const store = storage();
  if (!store) return;
  try {
    store.removeItem(STORAGE_KEY);
  } catch {
    // Ignore storage errors.
  }
}

export function resolvePreferredLanguageId(
  languages: readonly PreferredLanguage[],
): number | undefined {
  const saved = readPreferredLanguage();
  if (saved) {
    const byId = languages.find((item) => item.id === saved.id);
    if (byId) return byId.id;
    const byName = languages.find((item) => item.name === saved.name);
    if (byName) return byName.id;
  }
  return (
    languages.find(({ name }) => name === 'C++ 11')?.id ??
    languages.find(({ name }) => name === 'C++ 17')?.id ??
    languages[0]?.id
  );
}
