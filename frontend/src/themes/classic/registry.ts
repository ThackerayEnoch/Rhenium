import type { Component } from 'vue';
import type { PageId } from '@/theme/pages';

export interface ClassicPageDefinition {
  path: string;
  component: () => Promise<{ default: Component }>;
  requiresAuth?: boolean;
  guestOnly?: boolean;
  authLayout?: boolean;
  portalLayout?: boolean;
}

export const classicPages = {
  Home: {
    path: '/',
    component: () => import('./pages/HomePage.vue'),
    requiresAuth: true,
    portalLayout: true,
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
  Notice: {
    path: '/notices/:noticeId',
    component: () => import('./pages/portal/NoticePage.vue'),
    requiresAuth: true,
    portalLayout: true,
  },
  User: {
    path: '/users/:userId',
    component: () => import('./pages/portal/PublicProfilePage.vue'),
    requiresAuth: true,
    portalLayout: true,
  },
  Profile: {
    path: '/settings/profile',
    component: () => import('./pages/portal/ProfileSettingsPage.vue'),
    requiresAuth: true,
    portalLayout: true,
  },
  Ranking: {
    path: '/ranking',
    component: () => import('./pages/portal/RankingPage.vue'),
    requiresAuth: true,
    portalLayout: true,
  },
  Problems: {
    path: '/problems',
    component: () => import('./pages/problems/ProblemsPage.vue'),
    requiresAuth: true,
    portalLayout: true,
  },
  Problem: {
    path: '/problems/:problemId',
    component: () => import('./pages/problems/ProblemPage.vue'),
    requiresAuth: true,
    portalLayout: true,
  },
  Forbidden: {
    path: '/forbidden',
    component: () => import('./pages/ForbiddenPage.vue'),
    requiresAuth: true,
  },
  NotFound: {
    path: '/:pathMatch(.*)*',
    component: () => import('./pages/NotFoundPage.vue'),
    requiresAuth: true,
  },
} satisfies Record<PageId, ClassicPageDefinition>;
