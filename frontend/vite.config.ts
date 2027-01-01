import path from 'node:path';
import { defineConfig, lazyPlugins } from 'vite-plus';
import vue from '@vitejs/plugin-vue';
import legacy from '@vitejs/plugin-legacy';

const apiProxyTarget = process.env.VITE_PROXY_TARGET ?? 'http://127.0.0.1:8080';

function normalizeViteBase(raw: string | undefined): string {
  const trimmed = raw?.trim();
  if (!trimmed || trimmed === '/') return '/';
  const withLeadingSlash = trimmed.startsWith('/') ? trimmed : `/${trimmed}`;
  return `${withLeadingSlash.replace(/\/+$/, '')}/`;
}

const appBase = normalizeViteBase(process.env.VITE_APP_BASE ?? process.env.APP_BASE_PATH);
const appBasePrefix = appBase === '/' ? '' : appBase.slice(0, -1);

export default defineConfig({
  base: appBase,

  plugins: [
    lazyPlugins(() => [
      vue(),
      legacy({
        targets: ['defaults', 'not IE 11'],
        renderModernChunks: true,
        renderLegacyChunks: true,
        polyfills: ['es.promise', 'es.array.iterator'],
      }),
    ]),
  ],

  server: {
    port: 5173,
    proxy: {
      [`${appBasePrefix}/api`]: {
        target: apiProxyTarget,
        changeOrigin: true,
        rewrite: appBasePrefix ? (p) => p.slice(appBasePrefix.length) : undefined,
      },
      [`${appBasePrefix}/health`]: {
        target: apiProxyTarget,
        changeOrigin: true,
        rewrite: appBasePrefix ? (p) => p.slice(appBasePrefix.length) : undefined,
      },
    },
  },

  resolve: {
    alias: {
      '@': path.resolve(import.meta.dirname, './src'),
      '@contracts': path.resolve(import.meta.dirname, '../contracts/ts'),
    },
  },

  build: {
    sourcemap: true,
  },

  test: {
    environment: 'happy-dom',
    setupFiles: ['./src/test/setupHappyDom.ts'],
    include: ['src/**/*.test.ts'],
    globals: true,
  },

  lint: {
    ignorePatterns: ['node_modules/**', 'dist/**', '.vite/**', 'coverage/**'],
    rules: {},
  },

  fmt: {
    ignorePatterns: ['node_modules/**', 'dist/**', '.vite/**', 'coverage/**'],
    singleQuote: true,
    semi: true,
    printWidth: 100,
  },
});
