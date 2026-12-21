import {
  createRouter,
  createWebHistory,
  type RouteRecordRaw,
  type RouterHistory,
} from 'vue-router';
import type { AuthSession } from '@/features/auth/session';
import { canOpenAdminPage, isAdminPage } from '@/features/admin/access';
import { safeReturnPath } from '@/features/auth/session';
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
  history: RouterHistory = createWebHistory(import.meta.env.BASE_URL),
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

  routes.push({ path: '/admin/system-settings', redirect: { name: 'AdminSiteBasics' } });
  const router = createRouter({ history, routes });
  router.beforeEach(async (to, from) => {
    await auth.initialize();
    if (auth.state.status === 'first-password') {
      if (to.name === 'ChangePassword') return true;
      if (from.name === 'ChangePassword') return false;
      const redirect = to.meta.guestOnly ? safeReturnPath(to.query.redirect) : to.fullPath;
      return { name: 'ChangePassword', query: redirect ? { redirect } : undefined };
    }
    if (auth.state.status === 'authenticated' && to.meta.guestOnly) {
      return safeReturnPath(to.query.redirect) ?? '/';
    }
    if (!to.meta.guestOnly && auth.state.status !== 'authenticated') {
      return {
        path: '/login',
        query: to.fullPath !== '/' ? { redirect: to.fullPath } : undefined,
      };
    }
    if (isAdminPage(to.meta.pageId) && !canOpenAdminPage(auth.state.user, to.meta.pageId)) {
      return { name: 'Forbidden' };
    }
    return true;
  });
  return router;
}
