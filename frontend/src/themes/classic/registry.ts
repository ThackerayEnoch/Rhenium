import type { Component } from 'vue';
import type { PageId } from '@/theme/pages';

export interface ClassicPageDefinition {
  path: string;
  component: () => Promise<{ default: Component }>;
  requiresAuth?: true;
  guestOnly?: boolean;
  authLayout?: boolean;
  portalLayout?: boolean;
}

const contestShell = () => import('./pages/contests/homeworkDetail.vue');
const systemSettings = () => import('./pages/admin/settings/SystemSettingsView.vue');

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
  Submissions: {
    path: '/submissions',
    component: () => import('./pages/submissions/StatusIndex.vue'),
    requiresAuth: true,
    portalLayout: true,
  },
  Submission: {
    path: '/submissions/:submissionId',
    component: () => import('./pages/submissions/StatusDetail.vue'),
    requiresAuth: true,
    portalLayout: true,
  },
  Contests: {
    path: '/contests',
    component: () => import('./pages/contests/homeworkIndex.vue'),
    requiresAuth: true,
    portalLayout: true,
  },
  Contest: {
    path: '/contests/:contestId',
    component: contestShell,
    requiresAuth: true,
    portalLayout: true,
  },
  ContestProblems: {
    path: '/contests/:contestId/problems',
    component: contestShell,
    requiresAuth: true,
    portalLayout: true,
  },
  ContestProblem: {
    path: '/contests/:contestId/problems/:seq',
    component: () => import('./pages/contests/ContestProblemPage.vue'),
    requiresAuth: true,
    portalLayout: true,
  },
  ContestSubmissions: {
    path: '/contests/:contestId/submissions',
    component: contestShell,
    requiresAuth: true,
    portalLayout: true,
  },
  ContestRank: {
    path: '/contests/:contestId/rank',
    component: contestShell,
    requiresAuth: true,
    portalLayout: true,
  },
  ContestAnnouncements: {
    path: '/contests/:contestId/announcements',
    component: contestShell,
    requiresAuth: true,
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
    requiresAuth: true,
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
    requiresAuth: true,
    portalLayout: true,
  },
  AdminProblems: {
    path: '/admin/problems',
    component: () => import('./pages/admin/problem/ProblemList.vue'),
    requiresAuth: true,
  },
  NewProblem: {
    path: '/admin/problems/new',
    component: () => import('./pages/admin/problem/ProblemCreate.vue'),
    requiresAuth: true,
  },
  EditProblem: {
    path: '/admin/problems/:problemId/edit',
    component: () => import('./pages/admin/problem/ProblemEditView.vue'),
    requiresAuth: true,
  },
  Testcases: {
    path: '/admin/problems/:problemId/testcases',
    component: () => import('./pages/admin/problem/ProblemTestCase.vue'),
    requiresAuth: true,
  },
  Tags: {
    path: '/admin/tags',
    component: () => import('./pages/admin/problem/TagList.vue'),
    requiresAuth: true,
  },
  Rejudge: {
    path: '/admin/rejudge',
    component: () => import('./pages/admin/judge/RejudgeView.vue'),
    requiresAuth: true,
  },
  AdminContests: {
    path: '/admin/contests',
    component: () => import('./pages/admin/contest/ContestList.vue'),
    requiresAuth: true,
  },
  NewContest: {
    path: '/admin/contests/new',
    component: () => import('./pages/admin/contest/ContestCreate.vue'),
    requiresAuth: true,
  },
  EditContest: {
    path: '/admin/contests/:contestId/edit',
    component: () => import('./pages/admin/contest/ContestEdit.vue'),
    requiresAuth: true,
  },
  ContestStats: {
    path: '/admin/contests/:contestId/statistics',
    component: () => import('./pages/admin/contest/ContestStatistics.vue'),
    requiresAuth: true,
  },
  AdminDashboard: {
    path: '/admin/dashboard',
    component: () => import('./pages/admin/monitor/DashboardView.vue'),
    requiresAuth: true,
  },
  AdminNotices: {
    path: '/admin/notices',
    component: () => import('./pages/admin/notice/NoticeList.vue'),
    requiresAuth: true,
  },
  AdminSiteBasics: {
    path: '/admin/system-settings/site',
    component: systemSettings,
    requiresAuth: true,
  },
  AdminHomeBanners: {
    path: '/admin/system-settings/banners',
    component: systemSettings,
    requiresAuth: true,
  },
  AdminRegistrationPolicy: {
    path: '/admin/system-settings/registration',
    component: systemSettings,
    requiresAuth: true,
  },
  AdminFeaturePolicy: {
    path: '/admin/system-settings/features',
    component: systemSettings,
    requiresAuth: true,
  },
  Users: {
    path: '/admin/users',
    component: () => import('./pages/admin/user/UserList.vue'),
    requiresAuth: true,
  },
  UserImport: {
    path: '/admin/users/import',
    component: () => import('./pages/admin/user/UserImport.vue'),
    requiresAuth: true,
  },
  IpStrategies: {
    path: '/admin/users/ip-strategies',
    component: () => import('./pages/admin/user/UserIPWhitelist.vue'),
    requiresAuth: true,
  },
  OnlineUsers: {
    path: '/admin/users/online',
    component: () => import('./pages/admin/user/OnlineUsers.vue'),
    requiresAuth: true,
  },
  LoginLogs: {
    path: '/admin/users/login-logs',
    component: () => import('./pages/admin/user/LoginLog.vue'),
    requiresAuth: true,
  },
  Roles: {
    path: '/admin/roles',
    component: () => import('./pages/admin/perm/PermManage.vue'),
    requiresAuth: true,
  },
  Permissions: {
    path: '/admin/permissions',
    component: () => import('./pages/admin/perm/PermItem.vue'),
    requiresAuth: true,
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
