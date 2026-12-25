<script setup lang="ts">
import { computed, ref } from 'vue';
import Avatar from 'primevue/avatar';
import ProgressBar from 'primevue/progressbar';
import Tag from 'primevue/tag';
import type { PublicProfile } from '@/features/portal/api';
import { formatSolveRate } from '@/features/portal/profile';

const props = defineProps<{
  profile: Pick<PublicProfile, 'nickname' | 'profile' | 'roles' | 'stats'> & {
    created_at?: string;
  };
  avatarUrl?: string | null;
  avatarAlt: string;
  isOwn?: boolean;
}>();

const failedAvatar = ref<string>();
const visibleAvatar = computed(() =>
  props.avatarUrl && props.avatarUrl !== failedAvatar.value ? props.avatarUrl : undefined,
);

const avatarInitial = computed(() => {
  const trimmed = props.profile.nickname.trim();
  return trimmed ? Array.from(trimmed)[0]?.toUpperCase() : undefined;
});

const solveRate = computed(() => Number(formatSolveRate(props.profile.stats)));

const joinedDate = computed(() => {
  if (!props.profile.created_at) return null;
  const date = new Date(props.profile.created_at);
  if (!Number.isFinite(date.getTime())) return null;
  return new Intl.DateTimeFormat('zh-CN', { dateStyle: 'medium' }).format(date);
});

const roleSeverity: Record<string, string> = {
  sysadmin: 'danger',
  admin: 'warn',
  teacher: 'info',
  problem_editor: 'success',
};
</script>

<template>
  <div
    class="overflow-hidden rounded-xl border border-surface-200 bg-surface-0 shadow-sm dark:border-surface-800 dark:bg-surface-900"
  >
    <div
      class="h-16 border-b border-surface-200/80 bg-gradient-to-br from-emerald-500/15 via-emerald-500/5 to-sky-500/10 dark:border-surface-800 dark:from-emerald-400/15 dark:via-emerald-400/5 dark:to-sky-400/10"
      aria-hidden="true"
    />

    <div class="px-5 pb-5">
      <div class="-mt-8 mb-3 flex items-end justify-between gap-3">
        <Avatar
          :image="visibleAvatar"
          :label="visibleAvatar ? undefined : avatarInitial"
          :icon="visibleAvatar || avatarInitial ? undefined : 'pi pi-user'"
          :pt="{ image: { alt: avatarAlt, class: 'object-cover' } }"
          size="xlarge"
          shape="circle"
          class="!h-16 !w-16 shrink-0 border-4 border-surface-0 !bg-emerald-500 !text-xl font-bold !text-white shadow-sm dark:border-surface-900"
          @error="failedAvatar = visibleAvatar"
        />
        <Tag v-if="isOwn" severity="success" value="我的主页" class="!text-xs" />
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <h1 class="break-words text-xl font-bold tracking-tight text-color sm:text-2xl">
          {{ profile.nickname }}
        </h1>
        <Tag
          v-for="role in profile.roles"
          :key="role.code"
          :value="role.name"
          :severity="roleSeverity[role.code]"
          class="!text-xs"
        />
      </div>

      <div class="mt-1.5 flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted-color">
        <span v-if="profile.profile.school" class="inline-flex items-center gap-1">
          <i class="pi pi-building text-[11px]" aria-hidden="true" />
          {{ profile.profile.school }}
        </span>
        <span v-if="profile.profile.school && joinedDate" aria-hidden="true">·</span>
        <span v-if="joinedDate" class="inline-flex items-center gap-1 tabular-nums">
          <i class="pi pi-calendar text-[11px]" aria-hidden="true" />
          加入于 {{ joinedDate }}
        </span>
      </div>

      <!-- 2x2 Compact KPI Stats Grid (uses div instead of dl/dt to preserve 5-field basic info dt count) -->
      <div class="mt-5 grid grid-cols-2 gap-2.5">
        <div
          class="rounded-xl border border-surface-200/80 bg-surface-50/70 p-3 dark:border-surface-800 dark:bg-surface-800/40"
        >
          <div class="flex items-center justify-between text-xs text-muted-color">
            <span>已解决</span>
            <i
              class="pi pi-check-circle text-emerald-500 dark:text-emerald-400"
              aria-hidden="true"
            />
          </div>
          <div
            class="mt-1.5 text-2xl font-bold tracking-tight text-emerald-600 tabular-nums dark:text-emerald-400"
          >
            {{ profile.stats.solved_count.toLocaleString('zh-CN') }}
          </div>
        </div>

        <div
          class="rounded-xl border border-surface-200/80 bg-surface-50/70 p-3 dark:border-surface-800 dark:bg-surface-800/40"
        >
          <div class="flex items-center justify-between text-xs text-muted-color">
            <span>当前排名</span>
            <i class="pi pi-trophy text-amber-500 dark:text-amber-400" aria-hidden="true" />
          </div>
          <div class="mt-1.5 text-2xl font-bold tracking-tight text-color tabular-nums">
            {{ profile.stats.rank == null ? '—' : `#${profile.stats.rank}` }}
          </div>
        </div>

        <div
          class="rounded-xl border border-surface-200/80 bg-surface-50/70 p-3 dark:border-surface-800 dark:bg-surface-800/40"
        >
          <div class="flex items-center justify-between text-xs text-muted-color">
            <span>解决率</span>
            <i class="pi pi-percentage text-violet-500 dark:text-violet-400" aria-hidden="true" />
          </div>
          <div class="mt-1.5 text-xl font-bold tracking-tight text-color tabular-nums">
            {{ formatSolveRate(profile.stats) }}%
          </div>
          <ProgressBar
            :value="solveRate"
            :show-value="false"
            aria-hidden="true"
            class="mt-2 !h-1.5"
          />
        </div>

        <div
          class="rounded-xl border border-surface-200/80 bg-surface-50/70 p-3 dark:border-surface-800 dark:bg-surface-800/40"
        >
          <div class="flex items-center justify-between text-xs text-muted-color">
            <span>总提交</span>
            <i class="pi pi-inbox text-blue-500 dark:text-blue-400" aria-hidden="true" />
          </div>
          <div class="mt-1.5 text-xl font-bold tracking-tight text-color tabular-nums">
            {{ profile.stats.submission_count.toLocaleString('zh-CN') }}
          </div>
          <div class="mt-1 text-[11px] text-muted-color tabular-nums">
            AC {{ profile.stats.ac_count.toLocaleString('zh-CN') }} 次
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
