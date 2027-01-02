import { createApp } from 'vue';
import PrimeVue from 'primevue/config';
import ConfirmationService from 'primevue/confirmationservice';
import ToastService from 'primevue/toastservice';
import { useToast } from 'primevue/usetoast';
import NProgress from 'nprogress';
import Aura from '@primeuix/themes/aura';
import type { RouterHistory } from 'vue-router';
import App from './App.vue';
import { createAppRouter } from './routes';
import { appError } from './errors';
import { apiClientKey, createApiClient } from '@/api/client';
import { createAuthApi } from '@/features/auth/api';
import type { AuthApi } from '@/features/auth/session';
import { createAuthSession } from '@/features/auth/session';
import { authSessionKey } from '@/features/auth/injection';
import { attachAuthGuardMiddleware } from '@/features/auth/authGuardMiddleware';
import { createKeepalive } from '@/features/auth/keepalive';
import { toastGroupKey, useNotify } from '@/shared/notify';
import { contestAlertsKey, createContestAlertsController } from '@/features/contests/alerts';
import {
  createSubmissionWorkspace,
  submissionWorkspaceKey,
} from '@/features/submissions/workspace';
import { zhCN } from '@/themes/classic/locales/zh-cn';

let appCount = 0;

export function createRheniumApp(history?: RouterHistory, api?: AuthApi) {
  const app = createApp(App);
  const client = createApiClient();
  const auth = createAuthSession(api ?? createAuthApi(client));
  const router = createAppRouter(auth, history);

  const toastGroup = `rhenium-${++appCount}`;
  app.provide(apiClientKey, client);
  app.provide(authSessionKey, auth);
  app.provide(toastGroupKey, toastGroup);
  const submissions = createSubmissionWorkspace(auth, client);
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

  let alive = true;
  const stopKeepalive = createKeepalive(auth, client);
  const notify = app.runWithContext(useNotify);
  attachAuthGuardMiddleware(client, { auth, router, notify, isAlive: () => alive });
  app.use(router);
  const contestAlerts = createContestAlertsController({
    auth,
    client,
    router,
    toast: app.runWithContext(useToast),
    toastGroup,
  });
  app.provide(contestAlertsKey, contestAlerts);
  app.onUnmount(() => {
    alive = false;
    contestAlerts.dispose();
    stopKeepalive();
    auth.dispose();
  });

  return { app, router, auth, client };
}
