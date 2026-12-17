import {
  createRouter,
  createWebHistory,
  type RouteRecordRaw,
  type RouterHistory,
} from 'vue-router';
import type { PageId } from '@/theme/pages';
import { classicPages } from '@/themes/classic/registry';

declare module 'vue-router' {
  interface RouteMeta {
    pageId: PageId;
  }
}

export function createAppRouter(
  history: RouterHistory = createWebHistory(import.meta.env.BASE_URL),
) {
  const routes: RouteRecordRaw[] = (Object.keys(classicPages) as PageId[]).map((pageId) => {
    const page = classicPages[pageId];
    return {
      path: page.path,
      name: pageId,
      component: page.component,
      meta: { pageId },
    };
  });

  return createRouter({ history, routes });
}
