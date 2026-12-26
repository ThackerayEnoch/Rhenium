<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { RouterLink, useRoute } from 'vue-router';
import Badge from 'primevue/badge';
import Button from 'primevue/button';
import ProgressBar from 'primevue/progressbar';
import ProgressSpinner from 'primevue/progressspinner';
import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { listClarifications, type ContestLineupEntry } from '@/features/contests/api';
import { useContest } from '@/features/contests/contest';
import { useContestResource } from '@/features/contests/resource';
import { useContestStatistics } from '@/features/problems/statistics';
import AccessDenied from '../../components/AccessDenied.vue';
import VerdictStatisticsCard from '../../components/VerdictStatisticsCard.vue';
import StatusIndex from '../submissions/StatusIndex.vue';
import IntroComponent from './IntroComponent.vue';
import JoinHomeworkComponent from './JoinHomeworkComponent.vue';
import ProblemsComponent from './ProblemsComponent.vue';
import RankingComponent from './RankingComponent.vue';
import NotificationComponent from './NotificationComponent.vue';
import ClarificationsComponent from './ClarificationsComponent.vue';
import {
  accessLabel,
  contestTime,
  formatContestTime,
  sequenceLabel,
  useDisplayClock,
} from './presentation';

const route = useRoute();
const notify = useNotify();
const client = useApiClient();
const {
  data: homework,
  id,
  loading,
  failure,
  reload,
  phase,
  openContent,
  offerJoin,
  joining,
  joinFailure,
  password,
  join,
  authenticated,
} = useContest();
const tabForPage = {
  Contest: 'intro',
  ContestProblems: 'problems',
  ContestRank: 'ranking',
  ContestSubmissions: 'submissions',
  ContestAnnouncements: 'notifications',
  Clarifications: 'clarifications',
  Clarification: 'clarifications',
} as const;
const selectedTab = computed(
  () => tabForPage[route.meta.pageId as keyof typeof tabForPage] ?? 'intro',
);
const statisticsContestId = computed(() =>
  selectedTab.value === 'problems' && openContent.value && !offerJoin.value ? id.value : undefined,
);
const unreadClarificationKey = computed(() =>
  homework.value?.can_manage && openContent.value ? homework.value.id : undefined,
);
const staffClarifications = useContestResource(
  unreadClarificationKey,
  () => {
    const contestId = unreadClarificationKey.value;
    if (contestId === undefined) return undefined;
    return listClarifications(contestId, {}, client);
  },
  30000,
);
const adminUnreadClarifications = computed(() =>
  (staffClarifications.data.value ?? []).reduce((sum, item) => sum + item.admin_unread_count, 0),
);
const inspectedProblem = ref<ContestLineupEntry>();
watch(statisticsContestId, () => (inspectedProblem.value = undefined), { flush: 'sync' });
const problemStatistics = useContestStatistics(() => statisticsContestId.value);
const inspectedStatistics = computed(() =>
  problemStatistics.value?.find((row) => row.problem_id === inspectedProblem.value?.problem_id),
);
const now = useDisplayClock();
const receivedAt = ref(Date.now());
watch(
  homework,
  () => {
    receivedAt.value = Date.now();
  },
  { flush: 'sync' },
);
const currentTime = computed(() =>
  homework.value ? contestTime(homework.value, now.value, receivedAt.value) : now.value,
);
const timeProgress = computed(() => {
  if (!homework.value) return 0;
  const start = Date.parse(homework.value.start_time);
  const end = Date.parse(homework.value.end_time);
  return Number(
    Math.min(100, Math.max(0, ((currentTime.value - start) * 100) / (end - start))).toFixed(2),
  );
});
const remainingTime = computed(() => {
  if (!homework.value) return '';
  const start = Date.parse(homework.value.start_time);
  const end = Date.parse(homework.value.end_time);
  const seconds = Math.floor(
    ((currentTime.value < start ? start : end) - currentTime.value) / 1000,
  );
  if (seconds <= 0) return currentTime.value < start ? '即将开始' : '00:00:00';
  const days = Math.floor(seconds / 86400);
  const hours = Math.floor((seconds % 86400) / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const remaining = seconds % 60;
  const clock = [hours, minutes, remaining].map((value) => String(value).padStart(2, '0'));
  if (days) return `${days}天 ${clock.join(':')}`;
  if (hours) return clock.join(':');
  if (minutes) return clock.slice(1).join(':');
  return `${remaining}秒`;
});
watch(
  () =>
    homework.value &&
    phase.value !== 'ended' &&
    currentTime.value >=
      Date.parse(phase.value === 'upcoming' ? homework.value.start_time : homework.value.end_time),
  (crossed) => {
    if (crossed) void reload();
  },
);
async function handleJoin() {
  if (await join()) notify.success('提示', '加入比赛成功');
}
function getProgressBarColor(accuracy: number) {
  if (accuracy < 40) return 'progress-80';
  if (accuracy < 60) return 'progress-60';
  if (accuracy < 80) return 'progress-40';
  return 'progress-20';
}
</script>

<template>
  <div v-if="loading && !homework" class="flex flex-col items-center justify-center h-screen">
    <ProgressSpinner
      style="width: 50px; height: 50px"
      strokeWidth="8"
      fill="transparent"
      animationDuration=".5s"
      aria-label="Custom ProgressSpinner"
    />
    <span class="mt-2 text-gray-500">加载数据中...</span>
  </div>
  <div class="w-full" v-else>
    <JoinHomeworkComponent
      v-if="homework && offerJoin"
      :public-contest="homework.access_mode === 'public'"
      :title="homework.title"
      :has-password="homework.has_password"
      v-model:password="password"
      :authenticated="authenticated"
      :isloading="joining"
      :failure="joinFailure"
      @join="handleJoin"
    />
    <AccessDenied
      class="[&_.bg-red-50]:hidden"
      v-else-if="failure?.status === 403"
      :message="failure.message"
      btnLabel="返回比赛"
      btnTo="/contests"
      btnIcon="pi pi-book"
    />
    <div v-else-if="!homework" class="text-center">
      <Button
        v-if="failure && failure.status !== 404 && failure.status !== 403"
        label="重试"
        @click="reload()"
      />
      <RouterLink to="/contests">返回比赛</RouterLink>
    </div>
    <div v-else-if="homework" class="felx flex-col w-full dark:bg-gray-800">
      <div class="w-full bg-white p-6 my-3 shadow-lg flex flex-col items-center dark:bg-gray-800">
        <div class="w-full flex justify-between items-center">
          <h1 class="my-2 font-bold text-gray-600 text-2xl text-center flex-grow dark:text-white">
            {{ homework.title }}
          </h1>
          <div class="mr-4 px-3 py-1 bg-blue-500 rounded-md text-white flex items-center space-x-1">
            <svg
              class="w-4 h-4"
              xmlns="http://www.w3.org/2000/svg"
              fill="none"
              viewBox="0 0 24 24"
              stroke-width="1.5"
              stroke="currentColor"
            >
              <path
                stroke-linecap="round"
                stroke-linejoin="round"
                d="M16.5 18.75h-9m9 0a3 3 0 0 1 3 3h-15a3 3 0 0 1 3-3m9 0v-3.375c0-.621-.503-1.125-1.125-1.125h-.871M7.5 18.75v-3.375c0-.621.504-1.125 1.125-1.125h.872m5.007 0H9.497m5.007 0a7.454 7.454 0 0 1-.982-3.172M9.497 14.25a7.454 7.454 0 0 0 .981-3.172M5.25 4.236c-.982.143-1.954.317-2.916.52A6.003 6.003 0 0 0 7.73 9.728M5.25 4.236V4.5c0 2.108.966 3.99 2.48 5.228M5.25 4.236V2.721C7.456 2.41 9.71 2.25 12 2.25c2.291 0 4.545.16 6.75.47v1.516M7.73 9.728a6.726 6.726 0 0 0 2.748 1.35m8.272-6.842V4.5c0 2.108-.966 3.99-2.48 5.228m2.48-5.492a46.32 46.32 0 0 1 2.916.52 6.003 6.003 0 0 1-5.395 4.972m0 0a6.726 6.726 0 0 1-2.749 1.35m0 0a6.772 6.772 0 0 1-3.044 0"
              />
            </svg>
            <span>ACM</span>
          </div>
        </div>
        <div class="w-full p-4">
          <ProgressBar
            :value="timeProgress"
            :showValue="true"
            :class="getProgressBarColor(timeProgress)"
          >
          </ProgressBar>
        </div>
        <div class="w-full p-4 flex items-center justify-between">
          <div>开始时间: {{ formatContestTime(homework.start_time) }}</div>
          <div
            :class="{
              'text-red-500 font-bold': currentTime < new Date(homework.start_time).getTime(),
            }"
          >
            {{ currentTime < new Date(homework.start_time).getTime() ? '距离开始: ' : '剩余时间: '
            }}{{ remainingTime }}
          </div>
          <div>结束时间: {{ formatContestTime(homework.end_time) }}</div>
        </div>
      </div>
      <!--作业信息-->
      <div class="w-full bg-white p-3 shadow-lg dark:bg-gray-800">
        <div class="w-full p-2 flex items-center justify-start space-x-10">
          <RouterLink
            :to="{ name: 'Contest', params: { contestId: homework.id } }"
            :class="{ 'text-blue-500 border-b-2 border-blue-500': selectedTab === 'intro' }"
            class="hover:border-b-2 hover:border-blue-500 hover:text-blue-500"
          >
            <svg
              class="w-4 h-4 inline-block"
              xmlns="http://www.w3.org/2000/svg"
              viewBox="0 0 24 24"
              fill="currentColor"
            >
              <path
                d="M11.47 3.841a.75.75 0 0 1 1.06 0l8.69 8.69a.75.75 0 1 0 1.06-1.061l-8.689-8.69a2.25 2.25 0 0 0-3.182 0l-8.69 8.69a.75.75 0 1 0 1.061 1.06l8.69-8.689Z"
              />
              <path
                d="m12 5.432 8.159 8.159c.03.03.06.058.091.086v6.198c0 1.035-.84 1.875-1.875 1.875H15a.75.75 0 0 1-.75-.75v-4.5a.75.75 0 0 0-.75-.75h-3a.75.75 0 0 0-.75.75V21a.75.75 0 0 1-.75.75H5.625a1.875 1.875 0 0 1-1.875-1.875v-6.198a2.29 2.29 0 0 0 .091-.086L12 5.432Z"
              />
            </svg>
            比赛简介
          </RouterLink>
          <RouterLink
            v-if="openContent"
            :to="{ name: 'ContestProblems', params: { contestId: homework.id } }"
            :class="{ 'text-blue-500 border-b-2 border-blue-500': selectedTab === 'problems' }"
            class="hover:border-b-2 hover:border-blue-500 hover:text-blue-500"
          >
            <svg
              class="w-5 h-5 inline-block"
              xmlns="http://www.w3.org/2000/svg"
              viewBox="0 0 24 24"
              fill="currentColor"
            >
              <path
                fill-rule="evenodd"
                d="M2.625 6.75a1.125 1.125 0 1 1 2.25 0 1.125 1.125 0 0 1-2.25 0Zm4.875 0A.75.75 0 0 1 8.25 6h12a.75.75 0 0 1 0 1.5h-12a.75.75 0 0 1-.75-.75ZM2.625 12a1.125 1.125 0 1 1 2.25 0 1.125 1.125 0 0 1-2.25 0ZM7.5 12a.75.75 0 0 1 .75-.75h12a.75.75 0 0 1 0 1.5h-12A.75.75 0 0 1 7.5 12Zm-4.875 5.25a1.125 1.125 0 1 1 2.25 0 1.125 1.125 0 0 1-2.25 0Zm4.875 0a.75.75 0 0 1 .75-.75h12a.75.75 0 0 1 0 1.5h-12a.75.75 0 0 1-.75-.75Z"
                clip-rule="evenodd"
              />
            </svg>
            题目列表
          </RouterLink>
          <span v-else class="text-gray-400 cursor-not-allowed">
            <svg
              class="w-5 h-5 inline-block"
              xmlns="http://www.w3.org/2000/svg"
              viewBox="0 0 24 24"
              fill="currentColor"
            >
              <path
                fill-rule="evenodd"
                d="M2.625 6.75a1.125 1.125 0 1 1 2.25 0 1.125 1.125 0 0 1-2.25 0Zm4.875 0A.75.75 0 0 1 8.25 6h12a.75.75 0 0 1 0 1.5h-12a.75.75 0 0 1-.75-.75ZM2.625 12a1.125 1.125 0 1 1 2.25 0 1.125 1.125 0 0 1-2.25 0ZM7.5 12a.75.75 0 0 1 .75-.75h12a.75.75 0 0 1 0 1.5h-12A.75.75 0 0 1 7.5 12Zm-4.875 5.25a1.125 1.125 0 1 1 2.25 0 1.125 1.125 0 0 1-2.25 0Zm4.875 0a.75.75 0 0 1 .75-.75h12a.75.75 0 0 1 0 1.5h-12a.75.75 0 0 1-.75-.75Z"
                clip-rule="evenodd"
              />
            </svg>
            题目列表
          </span>
          <RouterLink
            v-if="openContent"
            :to="{ name: 'ContestRank', params: { contestId: homework.id } }"
            :class="{ 'text-blue-500 border-b-2 border-blue-500': selectedTab === 'ranking' }"
            class="hover:border-b-2 hover:border-blue-500 hover:text-blue-500"
          >
            <svg
              class="w-4 h-4 inline-block"
              xmlns="http://www.w3.org/2000/svg"
              fill="none"
              viewBox="0 0 24 24"
              stroke-width="1.5"
              stroke="currentColor"
            >
              <path
                stroke-linecap="round"
                stroke-linejoin="round"
                d="M16.5 18.75h-9m9 0a3 3 0 0 1 3 3h-15a3 3 0 0 1 3-3m9 0v-3.375c0-.621-.503-1.125-1.125-1.125h-.871M7.5 18.75v-3.375c0-.621.504-1.125 1.125-1.125h.872m5.007 0H9.497m5.007 0a7.454 7.454 0 0 1-.982-3.172M9.497 14.25a7.454 7.454 0 0 0 .981-3.172M5.25 4.236c-.982.143-1.954.317-2.916.52A6.003 6.003 0 0 0 7.73 9.728M5.25 4.236V4.5c0 2.108.966 3.99 2.48 5.228M5.25 4.236V2.721C7.456 2.41 9.71 2.25 12 2.25c2.291 0 4.545.16 6.75.47v1.516M7.73 9.728a6.726 6.726 0 0 0 2.748 1.35m8.272-6.842V4.5c0 2.108-.966 3.99-2.48 5.228m2.48-5.492a46.32 46.32 0 0 1 2.916.52 6.003 6.003 0 0 1-5.395 4.972m0 0a6.726 6.726 0 0 1-2.749 1.35m0 0a6.772 6.772 0 0 1-3.044 0"
              />
            </svg>
            排行榜
          </RouterLink>
          <span v-else class="text-gray-400 cursor-not-allowed">
            <svg
              class="w-4 h-4 inline-block"
              xmlns="http://www.w3.org/2000/svg"
              fill="none"
              viewBox="0 0 24 24"
              stroke-width="1.5"
              stroke="currentColor"
            >
              <path
                stroke-linecap="round"
                stroke-linejoin="round"
                d="M16.5 18.75h-9m9 0a3 3 0 0 1 3 3h-15a3 3 0 0 1 3-3m9 0v-3.375c0-.621-.503-1.125-1.125-1.125h-.871M7.5 18.75v-3.375c0-.621.504-1.125 1.125-1.125h.872m5.007 0H9.497m5.007 0a7.454 7.454 0 0 1-.982-3.172M9.497 14.25a7.454 7.454 0 0 0 .981-3.172M5.25 4.236c-.982.143-1.954.317-2.916.52A6.003 6.003 0 0 0 7.73 9.728M5.25 4.236V4.5c0 2.108.966 3.99 2.48 5.228M5.25 4.236V2.721C7.456 2.41 9.71 2.25 12 2.25c2.291 0 4.545.16 6.75.47v1.516M7.73 9.728a6.726 6.726 0 0 0 2.748 1.35m8.272-6.842V4.5c0 2.108-.966 3.99-2.48 5.228m2.48-5.492a46.32 46.32 0 0 1 2.916.52 6.003 6.003 0 0 1-5.395 4.972m0 0a6.726 6.726 0 0 1-2.749 1.35m0 0a6.772 6.772 0 0 1-3.044 0"
              />
            </svg>
            排行榜
          </span>
          <RouterLink
            v-if="openContent"
            :to="{ name: 'ContestSubmissions', params: { contestId: homework.id } }"
            :class="{ 'text-blue-500 border-b-2 border-blue-500': selectedTab === 'submissions' }"
            class="hover:border-b-2 hover:border-blue-500 hover:text-blue-500"
          >
            <svg
              class="w-5 h-5 inline-block"
              xmlns="http://www.w3.org/2000/svg"
              fill="none"
              viewBox="0 0 24 24"
              stroke-width="1.5"
              stroke="currentColor"
            >
              <path
                stroke-linecap="round"
                stroke-linejoin="round"
                d="M9 12h3.75M9 15h3.75M9 18h3.75m3 .75H18a2.25 2.25 0 0 0 2.25-2.25V6.108c0-1.135-.845-2.098-1.976-2.192a48.424 48.424 0 0 0-1.123-.08m-5.801 0c-.065.21-.1.433-.1.664 0 .414.336.75.75.75h4.5a.75.75 0 0 0 .75-.75 2.25 2.25 0 0 0-.1-.664m-5.8 0A2.251 2.251 0 0 1 13.5 2.25H15c1.012 0 1.867.668 2.15 1.586m-5.8 0c-.376.023-.75.05-1.124.08C9.095 4.01 8.25 4.973 8.25 6.108V8.25m0 0H4.875c-.621 0-1.125.504-1.125 1.125v11.25c0 .621.504 1.125 1.125 1.125h9.75c.621 0 1.125-.504 1.125-1.125V9.375c0-.621-.504-1.125-1.125-1.125H8.25ZM6.75 12h.008v.008H6.75V12Zm0 3h.008v.008H6.75V15Zm0 3h.008v.008H6.75V18Z"
              />
            </svg>
            提交记录
          </RouterLink>
          <span v-else class="text-gray-400 cursor-not-allowed">
            <svg
              class="w-5 h-5 inline-block"
              xmlns="http://www.w3.org/2000/svg"
              fill="none"
              viewBox="0 0 24 24"
              stroke-width="1.5"
              stroke="currentColor"
            >
              <path
                stroke-linecap="round"
                stroke-linejoin="round"
                d="M9 12h3.75M9 15h3.75M9 18h3.75m3 .75H18a2.25 2.25 0 0 0 2.25-2.25V6.108c0-1.135-.845-2.098-1.976-2.192a48.424 48.424 0 0 0-1.123-.08m-5.801 0c-.065.21-.1.433-.1.664 0 .414.336.75.75.75h4.5a.75.75 0 0 0 .75-.75 2.25 2.25 0 0 0-.1-.664m-5.8 0A2.251 2.251 0 0 1 13.5 2.25H15c1.012 0 1.867.668 2.15 1.586m-5.8 0c-.376.023-.75.05-1.124.08C9.095 4.01 8.25 4.973 8.25 6.108V8.25m0 0H4.875c-.621 0-1.125.504-1.125 1.125v11.25c0 .621.504 1.125 1.125 1.125h9.75c.621 0 1.125-.504 1.125-1.125V9.375c0-.621-.504-1.125-1.125-1.125H8.25ZM6.75 12h.008v.008H6.75V12Zm0 3h.008v.008H6.75V15Zm0 3h.008v.008H6.75V18Z"
              />
            </svg>
            提交记录
          </span>
          <RouterLink
            :to="{ name: 'ContestAnnouncements', params: { contestId: homework.id } }"
            :class="{ 'text-blue-500 border-b-2 border-blue-500': selectedTab === 'notifications' }"
            class="hover:border-b-2 hover:border-blue-500 hover:text-blue-500"
          >
            <svg
              class="w-5 h-5 inline-block"
              xmlns="http://www.w3.org/2000/svg"
              fill="none"
              viewBox="0 0 24 24"
              stroke-width="1.5"
              stroke="currentColor"
            >
              <path
                stroke-linecap="round"
                stroke-linejoin="round"
                d="M10.34 15.84c-.688-.06-1.386-.09-2.09-.09H7.5a4.5 4.5 0 1 1 0-9h.75c.704 0 1.402-.03 2.09-.09m0 9.18c.253.962.584 1.892.985 2.783.247.55.06 1.21-.463 1.511l-.657.38c-.551.318-1.26.117-1.527-.461a20.845 20.845 0 0 1-1.44-4.282m3.102.069a18.03 18.03 0 0 1-.59-4.59c0-1.586.205-3.124.59-4.59m0 9.18a23.848 23.848 0 0 1 8.835 2.535M10.34 6.66a23.847 23.847 0 0 0 8.835-2.535m0 0A23.74 23.74 0 0 0 18.795 3m.38 1.125a23.91 23.91 0 0 1 1.014 5.395m-1.014 8.855c-.118.38-.245.754-.38 1.125m.38-1.125a23.91 23.91 0 0 0 1.014-5.395m0-3.46c.495.43.816 1.035.816 1.73 0 .695-.32 1.3-.816 1.73"
              />
            </svg>
            公告
          </RouterLink>
          <RouterLink
            v-if="openContent"
            :to="{ name: 'Clarifications', params: { contestId: homework.id } }"
            :class="{
              'text-blue-500 border-b-2 border-blue-500': selectedTab === 'clarifications',
            }"
            class="inline-flex items-center gap-1.5 hover:border-b-2 hover:border-blue-500 hover:text-blue-500"
          >
            <svg
              class="w-5 h-5 inline-block"
              xmlns="http://www.w3.org/2000/svg"
              fill="none"
              viewBox="0 0 24 24"
              stroke-width="1.5"
              stroke="currentColor"
            >
              <path
                stroke-linecap="round"
                stroke-linejoin="round"
                d="M7.5 8.25h9m-9 3H12m-9.75 1.51c0 1.6 1.123 2.994 2.707 3.227 1.129.166 2.27.293 3.423.379.35.026.67.21.865.501L12 21l2.755-4.133a1.14 1.14 0 0 1 .865-.501 48.172 48.172 0 0 0 3.423-.379c1.584-.233 2.707-1.626 2.707-3.228V6.741c0-1.602-1.123-2.995-2.707-3.228A48.394 48.394 0 0 0 12 3c-2.392 0-4.744.175-7.043.513C3.373 3.746 2.25 5.14 2.25 6.741v6.018Z"
              />
            </svg>
            <span>答疑</span>
            <Badge
              v-if="homework.can_manage && adminUnreadClarifications > 0"
              :value="adminUnreadClarifications"
              severity="warn"
              size="small"
            />
          </RouterLink>
        </div>
      </div>
      <div class="flex" style="align-items: flex-start">
        <div
          v-if="selectedTab == 'intro' || selectedTab == 'problems'"
          class="w-[25%] min-w-0 my-3 mr-3"
        >
          <div class="p-6 flex flex-col bg-white shadow-lg dark:bg-gray-800">
            <div class="flex justify-between items-center m-2">
              <span>比赛编号</span>
              <span>{{ homework.id }}</span>
            </div>
            <div class="flex justify-between items-center m-2">
              <span>比赛权限</span>
              <span>{{ accessLabel[homework.access_mode] }}赛</span>
            </div>
            <div class="flex justify-between items-center m-2">
              <span>完成题数</span>
              <span>{{ homework.solved_count }}</span>
            </div>
            <div class="flex justify-between items-center m-2">
              <span>总题目数</span>
              <span>{{ homework.problem_count }}</span>
            </div>
            <div class="flex justify-between items-center m-2">
              <span>作者</span>
              <span>{{ homework.creator_nickname || homework.creator_username }}</span>
            </div>
            <div class="flex justify-between items-center m-2">
              <span>最近更新</span>
              <span>{{ formatContestTime(homework.updated_at) }}</span>
            </div>
          </div>
          <VerdictStatisticsCard
            v-if="selectedTab === 'problems' && inspectedProblem"
            class="mt-4"
            :statistics="inspectedStatistics"
            :title="`${sequenceLabel(inspectedProblem.display_seq)}. ${inspectedProblem.title}`"
          />
        </div>
        <div
          class="w-full p-6 ml-0 my-3 flex bg-white shadow-lg flex flex-col dark:bg-gray-800 overflow-x-auto"
        >
          <IntroComponent
            v-if="selectedTab === 'intro'"
            :description="homework.description ?? ''"
          />
          <template v-else-if="openContent">
            <ProblemsComponent
              v-if="selectedTab === 'problems'"
              :key="homework.id"
              :contest-id="homework.id"
              @inspect="inspectedProblem = $event"
            />
            <RankingComponent
              v-else-if="selectedTab === 'ranking'"
              :key="homework.id"
              :contest-id="homework.id"
              :can-manage="homework.can_manage"
              :contest-title="homework.title"
            />
            <StatusIndex
              v-else-if="selectedTab === 'submissions'"
              :key="homework.id"
              :contest-id="homework.id"
            />
            <NotificationComponent
              v-else-if="selectedTab === 'notifications'"
              :key="homework.id"
              :contest-id="homework.id"
              :can-manage="homework.can_manage"
            />
            <ClarificationsComponent
              v-else-if="selectedTab === 'clarifications'"
              :key="homework.id"
              :contest="homework"
              @activity="staffClarifications.reload()"
            />
          </template>
          <p v-else role="status">
            {{ phase === 'upcoming' ? '竞赛尚未开始。' : '您没有权限访问此竞赛内容。' }}
          </p>
        </div>
        <!--显示不同导航栏内容-->
      </div>
    </div>
  </div>
</template>
<style scoped>
.progress-20 ::v-deep(.p-progressbar-value) {
  background-color: #f56c6c !important;
}

.progress-40 ::v-deep(.p-progressbar-value) {
  background-color: #e6a23c !important;
}

.progress-60 ::v-deep(.p-progressbar-value) {
  background-color: #1989fa !important;
}

.progress-80 ::v-deep(.p-progressbar-value) {
  background-color: #10b981 !important;
}
</style>
