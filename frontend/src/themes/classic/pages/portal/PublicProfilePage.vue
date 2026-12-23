<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import Button from 'primevue/button';
import Card from 'primevue/card';
import TabMenu from 'primevue/tabmenu';
import ProfileHeader from '@/themes/classic/components/ProfileHeader.vue';
import EmptyState from '@/shared/EmptyState.vue';
import ErrorState from '@/shared/ErrorState.vue';
import LoadingState from '@/shared/LoadingState.vue';
import { usePublicProfile } from '@/features/portal/profile';
import ProfileBasicInfoTab from './ProfileBasicInfoTab.vue';
import ProfileSecurityTab from './ProfileSecurityTab.vue';

const route = useRoute();
const router = useRouter();
const { profile, loading, failed, notFound, avatarUrl, isOwnProfile, loadProfile, updateProfile } =
  usePublicProfile();

const menuItems = computed(() => [
  { label: '基本信息' },
  ...(isOwnProfile.value ? [{ label: '安全设置' }] : []),
]);
const activeTab = computed(() => (isOwnProfile.value && route.query.tab === 'security' ? 1 : 0));
const editing = ref(false);
watch(
  () => profile.value?.id,
  () => (editing.value = false),
);

const fields = computed(() => {
  const user = profile.value;
  return [
    ['昵称', user?.nickname],
    ['学校', user?.profile.school],
    ['姓名', user?.profile.real_name],
    ['电子邮箱', user?.email],
    ['个人简介', user?.profile.signature],
  ];
});

function selectTab(index: number) {
  if (!isOwnProfile.value) return;
  void router.replace({
    query: { ...route.query, tab: index === 1 ? 'security' : undefined },
    hash: route.hash,
  });
}
</script>

<template>
  <LoadingState v-if="loading" />
  <EmptyState v-else-if="notFound" title="用户不存在" description="请检查用户地址后重试。" />
  <div v-else-if="failed" class="flex flex-col items-center gap-3">
    <ErrorState />
    <Button label="重试" severity="secondary" @click="loadProfile" />
  </div>
  <Card v-else-if="profile" class="mx-auto w-full shadow-lg" aria-label="用户主页">
    <template #title>
      <ProfileHeader :profile="profile" :avatar-url="avatarUrl" avatar-alt="用户头像" />
    </template>
    <template #content>
      <TabMenu
        :model="menuItems"
        aria-label="个人主页设置"
        :active-index="activeTab"
        class="mb-8"
        @update:active-index="selectTab"
      />
      <section v-show="activeTab === 0" class="space-y-6 sm:px-6" aria-label="基本信息">
        <dl v-if="!editing || !isOwnProfile" class="grid gap-4 sm:grid-cols-2">
          <div v-for="[label, value] in fields" :key="label" class="min-w-0 sm:last:col-span-2">
            <dt class="mb-2 text-surface-600 dark:text-surface-300">{{ label }}</dt>
            <dd
              class="whitespace-pre-wrap break-words rounded bg-surface-100 p-2 text-surface-900 dark:bg-surface-800 dark:text-surface-0"
            >
              {{ value?.trim() ? value : '—' }}
            </dd>
          </div>
        </dl>
        <ProfileBasicInfoTab
          v-if="isOwnProfile"
          :key="profile.id"
          v-model:editing="editing"
          :profile="profile"
          @updated="updateProfile"
        />
        <div v-else class="flex justify-end">
          <Button label="返回排行榜" severity="secondary" @click="router.push('/ranking')" />
        </div>
      </section>
      <ProfileSecurityTab v-if="activeTab === 1" />
    </template>
  </Card>
</template>
