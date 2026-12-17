import { createApp } from 'vue';
import PrimeVue from 'primevue/config';
import Aura from '@primeuix/themes/aura';
import type { RouterHistory } from 'vue-router';
import App from './App.vue';
import { createAppRouter } from './routes';
import { appError } from './errors';

export function createRheniumApp(history?: RouterHistory) {
  const app = createApp(App);
  const router = createAppRouter(history);

  app.use(router);
  router.onError(() => {
    appError.value = true;
  });

  app.use(PrimeVue, {
    theme: {
      preset: Aura,
      options: {
        darkModeSelector: '.app-dark',
      },
    },
  });

  return { app, router };
}
