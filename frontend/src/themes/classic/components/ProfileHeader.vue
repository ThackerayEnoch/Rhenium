<script setup lang="ts">
import { computed, ref } from 'vue';
import Avatar from 'primevue/avatar';
import Tag from 'primevue/tag';
import type { PublicProfile } from '@/features/portal/api';
import { formatSolveRate } from '@/features/portal/profile';

const props = defineProps<{
  profile: Pick<PublicProfile, 'nickname' | 'profile' | 'roles' | 'stats'>;
  avatarUrl?: string | null;
  avatarAlt: string;
}>();

const failedAvatar = ref<string>();
const visibleAvatar = computed(() =>
  props.avatarUrl && props.avatarUrl !== failedAvatar.value ? props.avatarUrl : undefined,
);
const roleSeverity: Record<string, string> = {
  sysadmin: 'danger',
  admin: 'warn',
  teacher: 'info',
  problem_editor: 'success',
};
</script>

<template>
  <div class="flex flex-col space-y-4">
    <div class="flex items-center gap-4">
      <Avatar
        :image="visibleAvatar"
        :icon="visibleAvatar ? undefined : 'pi pi-user'"
        :pt="{ image: { alt: avatarAlt } }"
        size="xlarge"
        shape="circle"
        class="bg-ujn-red text-white"
        @error="failedAvatar = visibleAvatar"
      />
      <div>
        <div class="flex items-center gap-2">
          <h1 class="text-3xl font-bold text-gray-800">{{ profile.nickname }}</h1>
          <Tag
            v-for="role in profile.roles"
            :key="role.code"
            :value="role.name"
            :severity="roleSeverity[role.code]"
          />
        </div>
        <span class="text-gray-500">{{ profile.profile.school || '\u00a0' }}</span>
      </div>
    </div>

    <!-- 统计卡片 -->
    <div class="grid grid-cols-2 md:grid-cols-4 gap-4">
      <div class="flex items-center bg-white dark:bg-gray-800 p-4 rounded-lg shadow-sm">
        <i class="pi pi-inbox text-blue-500 text-3xl"></i>
        <div class="ml-4">
          <div class="text-sm text-gray-500">总提交</div>
          <div class="text-2xl font-bold">{{ profile.stats.submission_count }}</div>
        </div>
      </div>
      <div class="flex items-center p-4 bg-white dark:bg-gray-800 rounded-lg shadow-sm">
        <i class="pi pi-check-circle text-green-500 text-3xl"></i>
        <div class="ml-4">
          <div class="text-sm text-gray-500">已解决</div>
          <div class="text-2xl font-bold">{{ profile.stats.solved_count }}</div>
        </div>
      </div>
      <div class="flex items-center p-4 bg-white dark:bg-gray-800 rounded-lg shadow-sm">
        <i class="pi pi-percentage text-purple-500 text-3xl"></i>
        <div class="ml-4">
          <div class="text-sm text-gray-500">解决率</div>
          <div class="text-2xl font-bold">{{ formatSolveRate(profile.stats) }}%</div>
        </div>
      </div>
      <div class="flex items-center p-4 bg-white dark:bg-gray-800 rounded-lg shadow-sm">
        <i class="pi pi-sort-numeric-up text-ujn-red text-3xl"></i>
        <div class="ml-4">
          <div class="text-sm text-gray-500">当前排名</div>
          <div class="text-2xl font-bold">
            {{ profile.stats.rank == null ? '—' : `#${profile.stats.rank}` }}
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
