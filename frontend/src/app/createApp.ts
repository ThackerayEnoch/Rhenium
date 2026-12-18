import { createApp } from 'vue';
import PrimeVue from 'primevue/config';
import ConfirmationService from 'primevue/confirmationservice';
import ToastService from 'primevue/toastservice';
import NProgress from 'nprogress';
import Aura from '@primeuix/themes/aura';
import type { RouterHistory } from 'vue-router';
import App from './App.vue';
import { createAppRouter } from './routes';
import { appError } from './errors';
import { authApi } from '@/features/auth/api';
import type { AuthApi } from '@/features/auth/session';
import { createAuthSession } from '@/features/auth/session';
import { authSessionKey } from '@/features/auth/injection';
import {
  createSubmissionWorkspace,
  submissionWorkspaceKey,
} from '@/features/submissions/workspace';
import { zhCN } from '@/themes/classic/locales/zh-cn';

export function createRheniumApp(history?: RouterHistory, api: AuthApi = authApi) {
  const app = createApp(App);
  const auth = createAuthSession(api);
  const router = createAppRouter(auth, history);

  app.provide(authSessionKey, auth);
  const submissions = createSubmissionWorkspace(auth);
  app.provide(submissionWorkspaceKey, submissions);
  app.onUnmount(submissions.dispose);
  router.beforeEach(() => {
    NProgress.start();
  });
  router.afterEach(() => {
    NProgress.done();
  });
  router.onError(() => {
    NProgress.done();
    appError.value = true;
  });

  app.use(router);
  app.use(PrimeVue, {
    locale: zhCN,
    theme: {
      preset: Aura,
      options: {
        darkModeSelector: '.app-dark',
      },
    },
  });

  app.use(ToastService);
  app.use(ConfirmationService);

  return { app, router, auth };
}
