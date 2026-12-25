<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import Button from 'primevue/button';
import Skeleton from 'primevue/skeleton';
import TabMenu from 'primevue/tabmenu';
import ProfileHeader from '@/themes/classic/components/ProfileHeader.vue';
import EmptyState from '@/shared/EmptyState.vue';
import ErrorState from '@/shared/ErrorState.vue';
import { usePublicProfile } from '@/features/portal/profile';
import ProfileBasicInfoTab from './ProfileBasicInfoTab.vue';
import ProfileSecurityTab from './ProfileSecurityTab.vue';

const route = useRoute();
const router = useRouter();
const { profile, loading, failed, notFound, avatarUrl, isOwnProfile, loadProfile, updateProfile } =
  usePublicProfile();

const menuItems = computed(() => [
  { label: '基本信息', icon: 'pi pi-id-card' },
  ...(isOwnProfile.value ? [{ label: '安全设置', icon: 'pi pi-shield' }] : []),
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
  <div
    v-if="loading"
    class="grid w-full min-w-0 items-start gap-5 lg:grid-cols-12"
    role="status"
    aria-label="加载用户主页"
  >
    <div
      class="rounded-xl border border-surface-200 bg-surface-0 p-5 shadow-sm dark:border-surface-800 dark:bg-surface-900 lg:col-span-4"
    >
      <div class="flex items-center gap-3">
        <Skeleton shape="circle" size="4rem" />
        <div class="flex-1 space-y-2">
          <Skeleton width="8rem" height="1.5rem" />
          <Skeleton width="6rem" height="1rem" />
        </div>
      </div>
      <div class="mt-5 grid grid-cols-2 gap-3">
        <Skeleton v-for="i in 4" :key="i" height="4.5rem" border-radius="0.75rem" />
      </div>
    </div>
    <div
      class="rounded-xl border border-surface-200 bg-surface-0 p-5 shadow-sm dark:border-surface-800 dark:bg-surface-900 lg:col-span-8"
    >
      <Skeleton width="12rem" height="2rem" class="mb-5" />
      <div class="grid gap-3 sm:grid-cols-2">
        <Skeleton v-for="i in 4" :key="i" height="4rem" border-radius="0.75rem" />
        <Skeleton class="sm:col-span-2" height="5.5rem" border-radius="0.75rem" />
      </div>
    </div>
  </div>

  <EmptyState v-else-if="notFound" title="用户不存在" description="请检查用户地址后重试。" />

  <div v-else-if="failed" class="flex flex-col items-center gap-3 py-8">
    <ErrorState />
    <Button label="重试" icon="pi pi-refresh" severity="secondary" outlined @click="loadProfile" />
  </div>

  <div
    v-else-if="profile"
    class="grid w-full min-w-0 items-start gap-5 lg:grid-cols-12"
    aria-label="用户主页"
  >
    <!-- Left 4 cols: Identity & Stats Sidebar -->
    <aside class="min-w-0 lg:sticky lg:top-24 lg:col-span-4">
      <ProfileHeader
        :profile="profile"
        :avatar-url="avatarUrl"
        avatar-alt="用户头像"
        :is-own="isOwnProfile"
      />
    </aside>

    <!-- Right 8 cols: Tabbed Profile & Security Card -->
    <div
      class="min-w-0 overflow-hidden rounded-xl border border-surface-200 bg-surface-0 shadow-sm dark:border-surface-800 dark:bg-surface-900 lg:col-span-8"
    >
      <div class="border-b border-surface-200/80 px-3 pt-1 dark:border-surface-800 sm:px-5">
        <TabMenu
          :model="menuItems"
          aria-label="个人主页设置"
          :active-index="activeTab"
          :pt="{
            tablist: { class: '!border-b-0' },
          }"
          @update:active-index="selectTab"
        />
      </div>

      <div class="p-5 sm:p-6">
        <section v-show="activeTab === 0" class="space-y-6" aria-label="基本信息">
          <div class="flex flex-wrap items-center justify-between gap-3">
            <div>
              <h2 class="text-base font-semibold text-color">
                {{ editing && isOwnProfile ? '编辑个人资料' : '个人资料' }}
              </h2>
              <p class="mt-0.5 text-xs text-muted-color">
                {{
                  editing && isOwnProfile
                    ? '保存后将同步更新主页展示与当前会话信息'
                    : '展示用户公开档案信息'
                }}
              </p>
            </div>
            <Button
              v-if="!isOwnProfile"
              label="返回排行榜"
              icon="pi pi-arrow-left"
              severity="secondary"
              outlined
              size="small"
              @click="router.push('/ranking')"
            />
          </div>

          <dl v-if="!editing || !isOwnProfile" class="grid gap-3.5 sm:grid-cols-2">
            <div
              v-for="[label, value] in fields"
              :key="label"
              class="min-w-0 rounded-xl border border-surface-200/80 bg-surface-50/60 px-4 py-3 dark:border-surface-800 dark:bg-surface-800/35 sm:last:col-span-2"
            >
              <dt class="text-xs font-medium text-muted-color">{{ label }}</dt>
              <dd
                class="mt-1 whitespace-pre-wrap break-words text-sm font-medium text-color"
                :class="!value?.trim() ? 'text-muted-color' : ''"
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
            :avatar-url="avatarUrl"
            @updated="updateProfile"
          />
        </section>

        <ProfileSecurityTab v-if="activeTab === 1" />
      </div>
    </div>
  </div>
</template>
