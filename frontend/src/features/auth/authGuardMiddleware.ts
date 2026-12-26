import type { Middleware } from 'openapi-fetch';
import type { Router } from 'vue-router';
import type { ApiClient } from '@/api/client';
import { markAuthResponseHandled } from '@/api/errors';
import { stripAppBase } from '@/shared/appBase';
import { safeReturnPath, type AuthSession } from './session';

const publicAuthRequests = new Set([
  'POST /api/auth/login',
  'POST /api/auth/login/legacy',
  'POST /api/auth/register',
  'POST /api/auth/logout',
  'GET /api/auth/registration-policy',
]);

interface RequestMeta {
  generation: number;
  isBootProbe: boolean;
}

interface AuthGuardOptions {
  auth: AuthSession;
  router: Router;
  notify: { warn: (message: string) => void };
  isAlive: () => boolean;
}

export function attachAuthGuardMiddleware(
  client: ApiClient,
  { auth, router, notify, isAlive }: AuthGuardOptions,
) {
  const requests = new WeakMap<Request, RequestMeta>();
  let expiredGeneration: number | undefined;
  const middleware: Middleware = {
    onRequest({ request }) {
      const pathname = stripAppBase(new URL(request.url).pathname);
      if (publicAuthRequests.has(`${request.method} ${pathname}`)) return;
      requests.set(request, {
        generation: auth.generation(),
        isBootProbe: auth.isInitializing() && pathname === '/api/users/me',
      });
    },
    async onResponse({ request, response }) {
      const meta = requests.get(request);
      if (!meta || meta.isBootProbe) return;
      const isCurrent = () =>
        isAlive() && meta.generation === auth.generation() && meta.generation !== expiredGeneration;
      if (response.status === 401) {
        markAuthResponseHandled(response);
        if (!isCurrent()) return;

        const status = auth.state.status;
        auth.invalidateSession();
        // Watches in the departing view may issue more requests while the redirect is pending.
        expiredGeneration = auth.generation();
        const route = router.currentRoute.value;
        if (!route.meta.guestOnly) {
          const redirect = safeReturnPath(route.fullPath);
          void router.replace({ path: '/login', query: redirect ? { redirect } : undefined });
        }
        if (status === 'authenticated' || status === 'first-password') {
          notify.warn('登录状态已失效，请重新登录');
        }
      } else if (response.status === 403) {
        const body: unknown = await response
          .clone()
          .json()
          .catch(() => null);
        if (!body || typeof body !== 'object' || !('code' in body)) return;
        if (body.code !== 'AUTH_FIRST_PASSWORD_REQUIRED') return;

        markAuthResponseHandled(response);
        if (!isCurrent() || !auth.setFirstPasswordRequired()) return;
        const route = router.currentRoute.value;
        if (route.name === 'ChangePassword') return;
        const redirect = safeReturnPath(
          route.meta.guestOnly ? route.query.redirect : route.fullPath,
        );
        void router.replace({ name: 'ChangePassword', query: redirect ? { redirect } : undefined });
      }
    },
  };

  // Keep the middleware on this app's client so in-flight responses are consumed after unmount.
  client.use(middleware);
}
