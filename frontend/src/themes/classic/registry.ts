import type { Component } from 'vue';
import type { PageId } from '@/theme/pages';

export interface ClassicPageDefinition {
  path: string;
  component: () => Promise<{ default: Component }>;
  requiresAuth?: boolean;
  guestOnly?: boolean;
  authLayout?: boolean;
}

export const classicPages = {
  Home: {
    path: '/',
    component: () => import('./pages/HomePage.vue'),
  },
  Login: {
    path: '/login',
    component: () => import('./pages/auth/LoginPage.vue'),
    guestOnly: true,
    authLayout: true,
  },
  Register: {
    path: '/register',
    component: () => import('./pages/auth/RegisterPage.vue'),
    guestOnly: true,
    authLayout: true,
  },
  ChangePassword: {
    path: '/change-password',
    component: () => import('./pages/auth/ChangePasswordPage.vue'),
    requiresAuth: true,
    authLayout: true,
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
