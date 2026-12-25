import path from 'node:path';
import { defineConfig, lazyPlugins } from 'vite-plus';
import vue from '@vitejs/plugin-vue';
import legacy from '@vitejs/plugin-legacy';

const apiProxyTarget = process.env.VITE_PROXY_TARGET ?? 'http://127.0.0.1:8080';

export default defineConfig({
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
      '/api': {
        target: apiProxyTarget,
        changeOrigin: true,
      },
      '/health': {
        target: apiProxyTarget,
        changeOrigin: true,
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
    include: ['src/**/*.test.ts'],
    globals: true,
  },

  lint: {
    rules: {},
  },

  fmt: {
    singleQuote: true,
    semi: true,
    printWidth: 100,
  },
});
