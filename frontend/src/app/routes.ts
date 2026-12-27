import {
  createRouter,
  createWebHistory,
  stringifyQuery,
  type RouteRecordRaw,
  type RouterHistory,
} from 'vue-router';
import type { AuthSession } from '@/features/auth/session';
import { canOpenAdminPage, isAdminPage } from '@/features/admin/access';
import { safeReturnPath } from '@/features/auth/session';
import { APP_BASE_URL } from '@/shared/appBase';
import type { PageId } from '@/theme/pages';
import { classicPages, type ClassicPageDefinition } from '@/themes/classic/registry';

declare module 'vue-router' {
  interface RouteMeta {
    pageId: PageId;
    requiresAuth: boolean;
    guestOnly: boolean;
    authLayout: boolean;
    portalLayout: boolean;
  }
}

export function createAppRouter(
  auth: AuthSession,
  history: RouterHistory = createWebHistory(APP_BASE_URL),
) {
  const routes: RouteRecordRaw[] = (Object.keys(classicPages) as PageId[]).map((pageId) => {
    const page: ClassicPageDefinition = classicPages[pageId];
    return {
      path: page.path,
      name: pageId,
      component: page.component,
      meta: {
        pageId,
        requiresAuth: page.requiresAuth ?? false,
        guestOnly: page.guestOnly ?? false,
        authLayout: page.authLayout ?? false,
        portalLayout: page.portalLayout ?? false,
      },
    };
  });

  routes.push({ path: '/home', redirect: { name: 'Home' } });
  routes.push({ path: '/admin/system-settings', redirect: { name: 'AdminSiteBasics' } });
  routes.push(
    { path: '/app/auth/password', redirect: { name: 'ChangePassword' } },
    { path: '/auth/password', redirect: { name: 'ChangePassword' } },
  );
  const router = createRouter({
    history,
    routes,
    stringifyQuery: (query) =>
      stringifyQuery(query).replace(
        /(^|&)redirect=([^&]*)/g,
        (_, prefix: string, target: string) => `${prefix}redirect=${target.replaceAll('/', '%2F')}`,
      ),
  });
  router.beforeEach(async (to, from) => {
    await auth.initialize();
    if (
      auth.state.status === 'first-password' ||
      (auth.state.status === 'authenticated' && auth.state.user?.password_initialized === false)
    ) {
      if (to.name === 'ChangePassword') return true;
      if (from.name === 'ChangePassword') return false;
      const redirect = safeReturnPath(to.meta.guestOnly ? to.query.redirect : to.fullPath);
      return { name: 'ChangePassword', query: redirect ? { redirect } : undefined };
    }
    if (auth.state.status === 'authenticated' && auth.state.user && to.name === 'ChangePassword') {
      return { name: 'User', params: { userId: auth.state.user.id }, query: { tab: 'security' } };
    }
    if (auth.state.status === 'authenticated' && to.meta.guestOnly) {
      return safeReturnPath(to.query.redirect) ?? '/';
    }
    if ((to.meta.requiresAuth ?? !to.meta.guestOnly) && auth.state.status !== 'authenticated') {
      const redirect = safeReturnPath(to.fullPath);
      return {
        path: '/login',
        query: redirect && redirect !== '/' ? { redirect } : undefined,
      };
    }
    if (isAdminPage(to.meta.pageId) && !canOpenAdminPage(auth.state.user, to.meta.pageId)) {
      return { name: 'Forbidden' };
    }
    return true;
  });
  return router;
}
