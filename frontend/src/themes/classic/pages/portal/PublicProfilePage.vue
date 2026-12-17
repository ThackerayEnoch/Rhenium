<script setup lang="ts">
import { computed } from 'vue';
import Button from 'primevue/button';
import Card from 'primevue/card';
import TabMenu from 'primevue/tabmenu';
import ProfileHeader from '@/themes/classic/components/ProfileHeader.vue';
import EmptyState from '@/shared/EmptyState.vue';
import ErrorState from '@/shared/ErrorState.vue';
import LoadingState from '@/shared/LoadingState.vue';
import { useRouter } from 'vue-router';
import { usePublicProfile } from '@/features/portal/profile';

const router = useRouter();
const { profile, loading, failed, notFound, avatarUrl, isOwnProfile, loadProfile } =
  usePublicProfile();

const menuItems = computed(() => [
  { label: '基本信息' },
  ...(isOwnProfile.value
    ? [{ label: '安全设置', command: () => router.push('/change-password') }]
    : []),
]);
</script>

<template>
  <LoadingState v-if="loading" />
  <EmptyState v-else-if="notFound" title="用户不存在" description="请检查用户地址后重试。" />
  <div v-else-if="failed" class="flex flex-col items-center gap-3">
    <ErrorState />
    <Button label="重试" severity="secondary" @click="loadProfile" />
  </div>
  <Card v-else-if="profile" class="w-full mx-auto shadow-lg" aria-label="用户主页">
    <!-- 头部区域增强 -->
    <template #title>
      <ProfileHeader :profile="profile" :avatar-url="avatarUrl" avatar-alt="用户头像" />
    </template>
    <template #content>
      <!-- 导航菜单 -->
      <TabMenu :model="menuItems" class="mb-8" />
      <!-- 基本信息区域 -->
      <section class="space-y-6 px-6" aria-label="基本信息">
        <div class="grid grid-cols-2 gap-6">
          <div>
            <label class="block text-gray-600 mb-2">用户名</label>
            <div
              class="w-full bg-gray-100 dark:bg-gray-800 p-2 bg-gray-100 rounded text-gray-800 dark:text-white"
            >
              {{ profile.username }}
            </div>
          </div>
          <div aria-hidden="true"></div>
          <div v-if="profile.profile.school">
            <label class="block text-gray-600 mb-2">学校</label>
            <div
              class="w-full p-2 bg-gray-100 dark:bg-gray-800 rounded text-gray-800 dark:text-white"
            >
              {{ profile.profile.school }}
            </div>
          </div>
          <div v-if="profile.profile.major">
            <label class="block text-gray-600 mb-2">专业</label>
            <div
              class="w-full p-2 bg-gray-100 dark:bg-gray-800 rounded text-gray-800 dark:text-white"
            >
              {{ profile.profile.major }}
            </div>
          </div>
          <div v-if="profile.profile.real_name">
            <label class="block text-gray-600 mb-2">姓名</label>
            <div
              class="w-full p-2 bg-gray-100 dark:bg-gray-800 rounded text-gray-800 dark:text-white"
            >
              {{ profile.profile.real_name }}
            </div>
          </div>
          <div v-if="profile.profile.signature">
            <label class="block text-gray-600 mb-2">个人简介</label>
            <div
              class="w-full p-2 bg-gray-100 dark:bg-gray-800 rounded text-gray-800 dark:text-white"
            >
              {{ profile.profile.signature }}
            </div>
          </div>
        </div>

        <div class="flex gap-4 justify-end">
          <Button
            v-if="isOwnProfile"
            label="编辑资料"
            icon="pi pi-pencil"
            @click="router.push('/settings/profile')"
          />
          <Button label="返回排行榜" severity="secondary" @click="router.push('/ranking')" />
        </div>
      </section>
    </template>
  </Card>
</template>
