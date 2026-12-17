import { createApp } from 'vue';
import PrimeVue from 'primevue/config';
import Aura from '@primeuix/themes/aura';
import type { RouterHistory } from 'vue-router';
import App from './App.vue';
import { createAppRouter } from './routes';
import { appError } from './errors';
import { authApi } from '@/features/auth/api';
import type { AuthApi } from '@/features/auth/session';
import { createAuthSession } from '@/features/auth/session';
import { authSessionKey } from '@/features/auth/injection';

export function createRheniumApp(history?: RouterHistory, api: AuthApi = authApi) {
  const app = createApp(App);
  const auth = createAuthSession(api);
  const router = createAppRouter(auth, history);

  app.provide(authSessionKey, auth);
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

  return { app, router, auth };
}
