import type { Theme } from '@/theme/pages';

// Preview-only routes must not ship their components in production.
const unavailable = () => import('./pages/Errors').then((m) => ({ default: m.NotFound }));
export const classic = {
  id: 'classic' as const,
  name: '经典主题',
  pages: {
    Home: () => import('./pages/Home'),
    Login: import.meta.env.DEV ? () => import('./pages/Login') : unavailable,
    Problems: import.meta.env.DEV ? () => import('./pages/Problems') : unavailable,
    AdminProblems: import.meta.env.DEV ? () => import('./pages/AdminProblems') : unavailable,
    Forbidden: () => import('./pages/Errors').then((m) => ({ default: m.Forbidden })),
    NotFound: () => import('./pages/Errors').then((m) => ({ default: m.NotFound })),
  },
} satisfies Theme;
