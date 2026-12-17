import type { Component } from 'vue';
import type { PageId } from '@/theme/pages';

export interface ClassicPageDefinition {
  path: string;
  component: () => Promise<{ default: Component }>;
}

/** Only pages delivered in V01 are registered; later batches extend this typed map. */
export const classicPages = {
  Home: {
    path: '/',
    component: () => import('./pages/HomePage.vue'),
  },
  Forbidden: {
    path: '/forbidden',
    component: () => import('./pages/ForbiddenPage.vue'),
  },
  NotFound: {
    path: '/:pathMatch(.*)*',
    component: () => import('./pages/NotFoundPage.vue'),
  },
} satisfies Record<PageId, ClassicPageDefinition>;
