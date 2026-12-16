import { lazy, Suspense } from 'react';
import { BrowserRouter, Route, Routes } from 'react-router';
import { ErrorBoundary } from './app/ErrorBoundary';
import { paths } from './app/routes';
import { Page, ThemeProvider } from './theme/ThemeHost';

const Preview = import.meta.env.DEV ? lazy(() => import('./features/preview/Preview')) : null;
export function App() {
  return (
    <ErrorBoundary>
      <BrowserRouter>
        <ThemeProvider>
          <Suspense fallback={<p role="status">正在加载…</p>}>
            <Routes>
              <Route
                path={paths.Home}
                element={
                  Preview ? <Preview id="Home" /> : <Page id="Home" model={{ notices: [] }} />
                }
              />
              {Preview &&
                (['Login', 'Problems', 'AdminProblems'] as const).map((id) => (
                  <Route key={id} path={paths[id]} element={<Preview key={id} id={id} />} />
                ))}
              <Route path={paths.Forbidden} element={<Page id="Forbidden" model={undefined} />} />
              <Route path={paths.NotFound} element={<Page id="NotFound" model={undefined} />} />
            </Routes>
          </Suspense>
        </ThemeProvider>
      </BrowserRouter>
    </ErrorBoundary>
  );
}
