import { afterEach, expect, it } from 'vite-plus/test';
import { createApp, h, nextTick, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import SiteHomeBanner from './SiteHomeBanner.vue';
import SiteFooterText from '../components/SiteFooterText.vue';
import SettingsBasics from './admin/settings/SettingsBasics.vue';

let app: App | undefined;
let root: HTMLElement | undefined;

afterEach(() => {
  app?.unmount();
  root?.remove();
});

async function mountComponent(renderFn: () => ReturnType<typeof h>) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { render: () => h('div') } },
      { path: '/notices/:id', component: { render: () => h('div') } },
      { path: '/docs/:slug', component: { render: () => h('div') } },
      { path: '/problems', component: { render: () => h('div') } },
    ],
  });
  await router.push('/');
  const host = document.createElement('div');
  root = host;
  document.body.append(host);
  app = createApp({ render: renderFn }).use(router).use(PrimeVue);
  app.mount(host);
  await nextTick();
  return host;
}

it('renders PrimeVue Carousel without prev/next navigator buttons and keeps indicators for multiple banners', async () => {
  const host = await mountComponent(() =>
    h(SiteHomeBanner, {
      banners: [
        { image_url: '/api/uploads/site/a.png', title: '横幅一', link_url: '/problems' },
        {
          image_url: 'https://images.example.test/b.png',
          title: '横幅二',
          link_url: 'https://github.com/ThackerayEnoch/Rhenium',
        },
      ],
    }),
  );

  expect(host.querySelector('.p-carousel')).toBeTruthy();
  expect(host.querySelector('.p-carousel-prev-button')).toBeNull();
  expect(host.querySelector('.p-carousel-next-button')).toBeNull();
  expect(host.textContent).not.toContain('上一张');
  expect(host.textContent).not.toContain('下一张');
  expect(host.querySelectorAll('.p-carousel-indicator-button').length).toBeGreaterThanOrEqual(2);
  const external = host.querySelector<HTMLAnchorElement>(
    'a[href="https://github.com/ThackerayEnoch/Rhenium"]',
  );
  expect(external?.getAttribute('target')).toBe('_blank');
  expect(external?.getAttribute('rel')).toBe('noopener noreferrer');
});

it('hides indicators for a single banner and falls back to the welcome image when all images fail', async () => {
  const host = await mountComponent(() =>
    h(SiteHomeBanner, {
      banners: [{ image_url: '/api/uploads/site/only.png', title: '单图', link_url: null }],
    }),
  );
  expect(host.querySelector('.p-carousel-indicator-list')).toBeNull();
  const img = host.querySelector('img');
  expect(img?.getAttribute('src')).toBe('/api/uploads/site/only.png');
  img?.dispatchEvent(new Event('error'));
  await nextTick();
  expect(host.querySelector('.p-carousel')).toBeNull();
  expect(host.querySelector('img')?.getAttribute('alt')).toBe('济南大学在线测评系统');
});

it('renders safe clickable links (including balanced parentheses), blocks brackets/XSS, and allows 512 non-BMP chars in SettingsBasics', async () => {
  const host = await mountComponent(() =>
    h(SettingsBasics, {
      value: {
        site_name: 'Rhenium OJ',
        subtitle: null,
        footer:
          '[条目](https://example.test/wiki/ABC_(2026))[文档](/docs/a(b)) [参考](https://example.test/a[b]) [bad](javascript:alert(1)) <script>x</script>',
      },
    }),
  );

  const textarea = host.querySelector<HTMLTextAreaElement>('#settings-site-footer');
  expect(textarea?.getAttribute('maxlength')).toBeNull();
  const preview = host.querySelector('[data-testid="footer-preview"]');
  expect(preview).toBeTruthy();
  const wiki = preview?.querySelector<HTMLAnchorElement>(
    'a[href="https://example.test/wiki/ABC_(2026)"]',
  );
  expect(wiki?.textContent?.trim()).toBe('条目');
  expect(wiki?.getAttribute('target')).toBe('_blank');
  expect(wiki?.getAttribute('rel')).toBe('noopener noreferrer');
  const docs = preview?.querySelector<HTMLAnchorElement>('a[href="/docs/a(b)"]');
  expect(docs?.textContent?.trim()).toBe('文档');
  expect(preview?.querySelectorAll('a')).toHaveLength(2);
  expect(preview?.querySelector('script')).toBeNull();
  expect(preview?.textContent).toContain('[参考](https://example.test/a[b])');
  expect(preview?.textContent).toContain('[bad](javascript:alert(1))');
  expect(preview?.textContent).toContain('<script>x</script>');

  // Also verify HomePage's direct SiteFooterText rendering matches SettingsBasics preview
  app?.unmount();
  root?.remove();
  const footerHost = await mountComponent(() =>
    h(SiteFooterText, {
      text: '[条目](https://example.test/wiki/ABC_(2026))[文档](/docs/a(b)) [参考](https://example.test/a[b])',
    }),
  );
  expect(footerHost.querySelectorAll('a')).toHaveLength(2);
  expect(
    footerHost.querySelector('a[href="https://example.test/wiki/ABC_(2026)"]')?.textContent?.trim(),
  ).toBe('条目');
  expect(footerHost.querySelector('a[href="/docs/a(b)"]')?.textContent?.trim()).toBe('文档');
  expect(footerHost.textContent).toContain('[参考](https://example.test/a[b])');
});
