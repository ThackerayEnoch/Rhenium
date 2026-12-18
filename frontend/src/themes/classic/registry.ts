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

const contestShell = () => import('./pages/contests/homeworkDetail.vue');

export const classicPages = {
  Home: {
    path: '/',
    component: () => import('./pages/HomePage.vue'),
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
    portalLayout: true,
  },
  User: {
    path: '/users/:userId',
    component: () => import('./pages/portal/PublicProfilePage.vue'),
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
    portalLayout: true,
  },
  Problems: {
    path: '/problems',
    component: () => import('./pages/problems/ProblemsPage.vue'),
    portalLayout: true,
  },
  Problem: {
    path: '/problems/:problemId',
    component: () => import('./pages/problems/ProblemPage.vue'),
    portalLayout: true,
  },
  Submissions: {
    path: '/submissions',
    component: () => import('./pages/submissions/StatusIndex.vue'),
    portalLayout: true,
  },
  Submission: {
    path: '/submissions/:submissionId',
    component: () => import('./pages/submissions/StatusDetail.vue'),
    portalLayout: true,
  },
  Contests: {
    path: '/contests',
    component: () => import('./pages/contests/homeworkIndex.vue'),
    portalLayout: true,
  },
  Contest: { path: '/contests/:contestId', component: contestShell, portalLayout: true },
  ContestProblems: {
    path: '/contests/:contestId/problems',
    component: contestShell,
    portalLayout: true,
  },
  ContestProblem: {
    path: '/contests/:contestId/problems/:seq',
    component: () => import('./pages/contests/ContestProblemPage.vue'),
    portalLayout: true,
  },
  ContestSubmissions: {
    path: '/contests/:contestId/submissions',
    component: contestShell,
    portalLayout: true,
  },
  ContestRank: { path: '/contests/:contestId/rank', component: contestShell, portalLayout: true },
  ContestAnnouncements: {
    path: '/contests/:contestId/announcements',
    component: contestShell,
    portalLayout: true,
  },
  Clarifications: {
    path: '/contests/:contestId/clarifications',
    component: contestShell,
    requiresAuth: true,
    portalLayout: true,
  },
  Clarification: {
    path: '/contests/:contestId/clarifications/:threadId',
    component: contestShell,
    requiresAuth: true,
    portalLayout: true,
  },
  Issues: {
    path: '/issues',
    component: () => import('./pages/issues/IssueReport.vue'),
    portalLayout: true,
  },
  NewIssue: {
    path: '/issues/new',
    component: () => import('./pages/issues/IssueCreate.vue'),
    requiresAuth: true,
    portalLayout: true,
  },
  Issue: {
    path: '/issues/:issueId',
    component: () => import('./pages/issues/IssueDetail.vue'),
    portalLayout: true,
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
