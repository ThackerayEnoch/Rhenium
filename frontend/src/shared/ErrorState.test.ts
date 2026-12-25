import { afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import { appError } from '@/app/errors';
import ErrorState from './ErrorState.vue';

let app: App | undefined;
let root: HTMLElement | undefined;

afterEach(() => {
  app?.unmount();
  root?.remove();
  appError.value = false;
});

async function mountErrorState(initialPath: string, reload = vi.fn()) {
  appError.value = true;
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', name: 'Home', component: { render: () => h('div', 'home') } },
      { path: '/problems/:id', name: 'Problem', component: { render: () => h('div', 'problem') } },
    ],
  });
  await router.push(initialPath);
  const host = document.createElement('div');
  root = host;
  document.body.append(host);
  app = createApp({ render: () => h(ErrorState, { reload }) })
    .use(router)
    .use(PrimeVue);
  app.mount(host);
  return { host, router, reload };
}

function findButton(container: ParentNode, label: string) {
  const control = Array.from(container.querySelectorAll('button')).find(
    (item) => item.textContent?.trim() === label,
  );
  if (!control) throw new Error(`Missing button: ${label}`);
  return control;
}

it('recovers to home and resets appError from a non-home error route', async () => {
  const { host, router } = await mountErrorState('/problems/42');
  expect(host.querySelector('[role="alert"]')?.textContent).toContain('页面暂时无法显示');
  expect(host.textContent).toContain('请返回首页后重试。如果问题持续，请联系管理员。');

  findButton(host, '返回首页').click();
  await vi.waitFor(() => {
    expect(router.currentRoute.value.name).toBe('Home');
    expect(router.currentRoute.value.fullPath).toBe('/');
    expect(appError.value).toBe(false);
  });
});

it('resets appError cleanly when already on the home route and supports reloading', async () => {
  const reload = vi.fn();
  const { host, router } = await mountErrorState('/', reload);

  findButton(host, '刷新页面').click();
  expect(reload).toHaveBeenCalledOnce();

  findButton(host, '返回首页').click();
  await vi.waitFor(() => {
    expect(router.currentRoute.value.name).toBe('Home');
    expect(appError.value).toBe(false);
  });
});
