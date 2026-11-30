import { defineConfig, lazyPlugins } from 'vite-plus';
import react from '@vitejs/plugin-react';

const apiProxyTarget = process.env.VITE_PROXY_TARGET ?? 'http://127.0.0.1:8080';

export default defineConfig({
  plugins: lazyPlugins(() => [react()]),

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

  build: {
    target: 'esnext',
    sourcemap: true,
  },

  test: {
    environment: 'happy-dom',
    include: ['src/**/*.test.{ts,tsx}'],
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
