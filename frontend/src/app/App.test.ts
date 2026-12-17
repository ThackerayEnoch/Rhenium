import { afterEach, describe, expect, it } from 'vite-plus/test';
import { nextTick } from 'vue';
import { createMemoryHistory } from 'vue-router';
import { createRheniumApp } from './createApp';
import { pageIds } from '@/theme/pages';
import { classicPages } from '@/themes/classic/registry';
import { appError } from './errors';

let mounted: ReturnType<typeof createRheniumApp> | undefined;
let root: HTMLDivElement | undefined;

afterEach(() => {
  appError.value = false;
  mounted?.app.unmount();
  root?.remove();
  mounted = undefined;
  root = undefined;
});

describe('classic application foundation', () => {
  it('registers one typed classic view for every V01 page id', () => {
    expect(Object.keys(classicPages).sort()).toEqual([...pageIds].sort());
  });

  it('renders the application shell at the root route without mock business data', async () => {
    root = document.createElement('div');
    document.body.append(root);
    mounted = createRheniumApp(createMemoryHistory());
    mounted.app.mount(root);
    await mounted.router.isReady();

    expect(root.querySelector('h1')?.textContent).toContain('Rhenium 在线评测系统');
    expect(root.textContent).toContain('业务页面尚未迁移');
    expect(root.textContent).not.toContain('A + B Problem');
  });

  it('renders the forbidden and catch-all routes as distinct states', async () => {
    root = document.createElement('div');
    document.body.append(root);
    mounted = createRheniumApp(createMemoryHistory());
    mounted.app.mount(root);
    await mounted.router.isReady();
    await mounted.router.push('/forbidden');
    await nextTick();

    expect(root.textContent).toContain('403');
    await mounted.router.push('/not-a-rhenium-route');
    await nextTick();
    expect(root.textContent).toContain('404');
  });
});
