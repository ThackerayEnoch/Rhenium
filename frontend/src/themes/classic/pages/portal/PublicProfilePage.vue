<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { RouterLink, useRoute, useRouter } from 'vue-router';
import Button from 'primevue/button';
import Tag from 'primevue/tag';
import { ApiError } from '@/api/errors';
import EmptyState from '@/shared/EmptyState.vue';
import ErrorState from '@/shared/ErrorState.vue';
import LoadingState from '@/shared/LoadingState.vue';
import { getPublicProfile, safeAvatarUrl, type PublicProfile } from '@/features/portal/api';
import { useAuthSession } from '@/features/auth/injection';

const route = useRoute();
const router = useRouter();
const auth = useAuthSession();
const profile = ref<PublicProfile | null>(null);
const loading = ref(true);
const failed = ref(false);
const notFound = ref(false);
const userId = computed(() => {
  const raw = route.params.userId;
  const value = Array.isArray(raw) ? raw[0] : raw;
  if (!value || !/^\d+$/.test(value)) return null;
  const parsed = Number(value);
  return Number.isSafeInteger(parsed) && parsed > 0 ? parsed : null;
});
const avatarUrl = computed(() => safeAvatarUrl(profile.value?.avatar_url));
const isOwnProfile = computed(
  () => profile.value !== null && auth.state.user?.id === profile.value.id,
);
const solveRate = computed(() => {
  const stats = profile.value?.stats;
  if (!stats || stats.submission_count === 0) return '0.0';
  return ((stats.solved_count / stats.submission_count) * 100).toFixed(1);
});

async function loadProfile() {
  loading.value = true;
  failed.value = false;
  notFound.value = false;
  profile.value = null;
  if (userId.value === null) {
    notFound.value = true;
    loading.value = false;
    return;
  }
  try {
    profile.value = await getPublicProfile(userId.value);
  } catch (error) {
    if (error instanceof ApiError && error.status === 404) notFound.value = true;
    else failed.value = true;
  } finally {
    loading.value = false;
  }
}

watch(userId, () => void loadProfile(), { immediate: true });
</script>

<template>
  <section class="legacy-profile-page" aria-label="用户主页">
    <LoadingState v-if="loading" />
    <EmptyState v-else-if="notFound" title="用户不存在" description="请检查用户地址后重试。" />
    <div v-else-if="failed" class="portal-load-error">
      <ErrorState />
      <Button label="重试" severity="secondary" @click="loadProfile" />
    </div>
    <article v-else-if="profile" class="legacy-profile-card">
      <header class="legacy-profile-heading">
        <img
          v-if="avatarUrl"
          class="legacy-profile-avatar"
          :src="avatarUrl ?? undefined"
          alt="用户头像"
        />
        <div v-else class="legacy-profile-avatar legacy-profile-avatar-empty" aria-hidden="true">
          <i class="pi pi-user" />
        </div>
        <div class="legacy-profile-identity">
          <div class="legacy-profile-name-row">
            <h1>{{ profile.nickname }}</h1>
            <Tag v-for="role in profile.roles" :key="role.code" :value="role.name" />
          </div>
          <p>{{ profile.profile.school || ' ' }}</p>
        </div>
      </header>

      <section class="legacy-profile-statistics" aria-label="用户统计">
        <div class="legacy-profile-stat">
          <i class="pi pi-inbox" aria-hidden="true" />
          <div><span>总提交</span><strong>{{ profile.stats.submission_count }}</strong></div>
        </div>
        <div class="legacy-profile-stat">
          <i class="pi pi-check-circle" aria-hidden="true" />
          <div><span>已解决</span><strong>{{ profile.stats.solved_count }}</strong></div>
        </div>
        <div class="legacy-profile-stat">
          <i class="pi pi-percentage" aria-hidden="true" />
          <div><span>解决率</span><strong>{{ solveRate }}%</strong></div>
        </div>
        <div class="legacy-profile-stat">
          <i class="pi pi-sort-numeric-up" aria-hidden="true" />
          <div>
            <span>当前排名</span>
            <strong>{{ profile.stats.rank == null ? '—' : `#${profile.stats.rank}` }}</strong>
          </div>
        </div>
      </section>

      <section class="legacy-profile-information" aria-labelledby="public-profile-title">
        <h2 id="public-profile-title">基本信息</h2>
        <dl>
          <div>
            <dt>用户名</dt>
            <dd>{{ profile.username }}</dd>
          </div>
          <div v-if="profile.profile.school">
            <dt>学校</dt>
            <dd>{{ profile.profile.school }}</dd>
          </div>
          <div v-if="profile.profile.major">
            <dt>专业</dt>
            <dd>{{ profile.profile.major }}</dd>
          </div>
          <div v-if="profile.profile.real_name">
            <dt>姓名</dt>
            <dd>{{ profile.profile.real_name }}</dd>
          </div>
          <div v-if="profile.profile.signature">
            <dt>个人简介</dt>
            <dd>{{ profile.profile.signature }}</dd>
          </div>
        </dl>
      </section>

      <div class="legacy-profile-actions">
        <Button
          v-if="isOwnProfile"
          label="编辑资料"
          icon="pi pi-pencil"
          @click="router.push('/settings/profile')"
        />
        <Button label="返回排行榜" severity="secondary" @click="router.push('/ranking')" />
      </div>
    </article>
  </section>
</template>
