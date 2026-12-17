/** Page identifiers are shared by the router and the delivered classic-view registry. */
export const pageIds = [
  'Home',
  'Login',
  'Register',
  'ChangePassword',
  'Forbidden',
  'NotFound',
] as const;

export type PageId = (typeof pageIds)[number];
