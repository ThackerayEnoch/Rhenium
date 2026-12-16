import { createContext, useContext, useState, useEffect, useRef, type ReactNode } from 'react';
import { classic } from '@/themes/classic/registry';
import type { PageId, PageModels, Theme, View } from './pages';

const themes = [classic] as const;
export type ThemeId = (typeof themes)[number]['id'];
function read(key: string) {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}
function save(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* Storage may be unavailable in private mode. */
  }
}

function usePreferences(catalog: readonly Theme[]) {
  const [active, setActive] = useState<Theme>(
    () => catalog.find((t) => t.id === read('oj.theme')) ?? classic,
  );
  const [dark, setDark] = useState(() => read('oj.mode') === 'dark');
  const [candidate, select] = useState<Theme | null>(null);
  const [failed, setFailed] = useState(false);
  function toggleDark() {
    save('oj.mode', dark ? 'light' : 'dark');
    setDark(!dark);
  }
  return { catalog, active, candidate, select, setActive, dark, toggleDark, failed, setFailed };
}
const Appearance = createContext<ReturnType<typeof usePreferences> | null>(null);
export function useAppearance() {
  const value = useContext(Appearance);
  if (!value) throw new Error('ThemeProvider required');
  return value;
}
export function ThemeProvider({
  children,
  catalog = themes,
}: {
  children: ReactNode;
  catalog?: readonly Theme[];
}) {
  const prefs = usePreferences(catalog);
  return (
    <Appearance.Provider value={prefs}>
      <div className={prefs.dark ? 'dark' : ''} data-theme={prefs.active.id}>
        {children}
        {prefs.failed && (
          <div
            role="alert"
            className="fixed inset-x-0 bottom-4 mx-auto w-fit rounded bg-red-800 p-3 text-white"
          >
            主题加载失败，已保留原页面。{' '}
            <button onClick={() => prefs.setFailed(false)}>关闭</button>
          </div>
        )}
      </div>
    </Appearance.Provider>
  );
}

// Keep the committed view mounted until the requested module (including CSS) is ready.
export function Page<K extends PageId>({ id, model }: { id: K; model: PageModels[K] }) {
  const { active, candidate, select, setActive, setFailed } = useAppearance();
  const [view, setView] = useState<{ theme: Theme; id: K; Component: View<K> } | null>(null);
  const [error, setError] = useState(false);
  const [attempt, retry] = useState(0);
  const focus = useRef<string | undefined>(undefined);
  const target = candidate ?? active;
  useEffect(() => {
    if (view?.theme === target && view.id === id) {
      if (candidate) select(null);
      return;
    }
    let live = true;
    setError(false);
    target.pages[id]().then(
      ({ default: Component }) => {
        if (!live) return;
        if (candidate) {
          focus.current = document.activeElement?.id;
          save('oj.theme', candidate.id);
          setActive(candidate);
          select(null);
          setFailed(false);
        }
        setView({ theme: target, id, Component });
      },
      () => {
        if (!live) return;
        if (candidate) {
          select(null);
          setFailed(true);
        } else setError(true);
      },
    );
    return () => {
      live = false;
    };
  }, [id, target, candidate, view, select, setActive, setFailed, attempt]);
  useEffect(() => {
    if (focus.current) {
      document.getElementById(focus.current)?.focus({ preventScroll: true });
      focus.current = undefined;
    }
  }, [view]);
  if (error)
    return (
      <main role="alert">
        页面加载失败。 <button onClick={() => retry((n) => n + 1)}>重试</button>
      </main>
    );
  if (!view || view.id !== id)
    return (
      <main role="status" className="mx-auto max-w-6xl p-8">
        <div className="mb-4 h-12 rounded-lg bg-muted motion-safe:animate-pulse" />
        正在加载页面…
      </main>
    );
  return <view.Component model={model} />;
}
