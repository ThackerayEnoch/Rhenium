const languageLabels = new Map([
  ['C++ 11', 'C++'],
  ['C++ 11 With O2', 'C++ With O2'],
  ['C 11', 'C'],
  ['C 11 With O2', 'C With O2'],
]);

export function formatLanguageName(name: string): string {
  return languageLabels.get(name) ?? name;
}
