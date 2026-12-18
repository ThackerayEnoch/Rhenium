/** Page identifiers are shared by the router and the delivered classic-view registry. */
export const pageIds = [
  'Home',
  'Login',
  'Register',
  'ChangePassword',
  'Notice',
  'User',
  'Profile',
  'Ranking',
  'Problems',
  'Problem',
  'Submissions',
  'Submission',
  'Contests',
  'Contest',
  'ContestProblems',
  'ContestProblem',
  'ContestSubmissions',
  'ContestRank',
  'ContestAnnouncements',
  'Clarifications',
  'Clarification',
  'Forbidden',
  'NotFound',
] as const;

export type PageId = (typeof pageIds)[number];
