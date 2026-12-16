import type { PageId } from '@/theme/pages';
export const paths = {
  Home: '/',
  Login: '/login',
  Problems: '/problems',
  AdminProblems: '/admin/problems',
  Forbidden: '/forbidden',
  NotFound: '*',
} as const satisfies Record<PageId, string>;
