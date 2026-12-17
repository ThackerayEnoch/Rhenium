<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref } from 'vue';
import { RouterLink, useRouter } from 'vue-router';
import Button from 'primevue/button';
import InputText from 'primevue/inputtext';
import Message from 'primevue/message';
import Textarea from 'primevue/textarea';
import { ApiError } from '@/api/errors';
import { authErrorMessage } from '@/features/auth/messages';
import { useAuthSession } from '@/features/auth/injection';
import {
  getCurrentProfile,
  safeAvatarUrl,
  updateCurrentProfile,
  uploadAvatar,
  type CurrentUser,
  type ProfileUpdate,
} from '@/features/portal/api';
import EmptyState from '@/shared/EmptyState.vue';
import ErrorState from '@/shared/ErrorState.vue';
import LoadingState from '@/shared/LoadingState.vue';

const auth = useAuthSession();
const router = useRouter();
const current = ref<CurrentUser | null>(null);
const loading = ref(true);
const loadFailed = ref(false);
const editMode = ref(false);
const saving = ref(false);
const uploading = ref(false);
const errorMessage = ref('');
const successMessage = ref('');
const selectedFile = ref<File | null>(null);
const fileInput = ref<HTMLInputElement | null>(null);
const previewUrl = ref<string | null>(null);
const draft = reactive({
  nickname: '',
  email: '',
  school: '',
  major: '',
  realName: '',
  signature: '',
});
const hasNicknamePermission = computed(() => {
  const user = current.value;
  if (!user) return false;
  return user.perms.includes('user:update:nickname');
});
const displayedAvatar = computed(
  () => previewUrl.value || safeAvatarUrl(current.value?.avatar_url),
);
const maxAvatarBytes = 10 * 1024 * 1024;
const acceptedAvatarTypes = new Set(['image/jpeg', 'image/png', 'image/gif', 'image/webp']);

function fillDraft(user: CurrentUser) {
  draft.nickname = user.nickname;
  draft.email = user.email ?? '';
  draft.school = user.profile.school ?? '';
  draft.major = user.profile.major ?? '';
  draft.realName = user.profile.real_name ?? '';
  draft.signature = user.profile.signature ?? '';
}

function releasePreview() {
  if (previewUrl.value) URL.revokeObjectURL(previewUrl.value);
  previewUrl.value = null;
}

function failExpiredSession() {
  auth.invalidateSession();
  void router.replace({ path: '/login', query: { redirect: '/settings/profile' } });
}

async function loadProfile() {
  loading.value = true;
  loadFailed.value = false;
  try {
    const user = await getCurrentProfile();
    current.value = user;
    auth.state.user = user;
    fillDraft(user);
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) failExpiredSession();
    else loadFailed.value = true;
  } finally {
    loading.value = false;
  }
}

function beginEdit() {
  if (!current.value) return;
  fillDraft(current.value);
  errorMessage.value = '';
  successMessage.value = '';
  editMode.value = true;
}

function cancelEdit() {
  if (current.value) fillDraft(current.value);
  errorMessage.value = '';
  editMode.value = false;
}

async function saveProfile() {
  if (!current.value || saving.value) return;
  errorMessage.value = '';
  successMessage.value = '';
  const nickname = draft.nickname.trim();
  if (hasNicknamePermission.value && nickname !== current.value.nickname && nickname.length < 2) {
    errorMessage.value = '昵称须至少为 2 个字符。';
    return;
  }
  const body: ProfileUpdate = {};
  const email = draft.email.trim();
  if (email !== (current.value.email ?? '')) body.email = email;
  if (hasNicknamePermission.value && nickname !== current.value.nickname) body.nickname = nickname;

  const profile: NonNullable<ProfileUpdate['profile']> = {};
  const fields = [
    ['school', draft.school, current.value.profile.school ?? ''],
    ['major', draft.major, current.value.profile.major ?? ''],
    ['real_name', draft.realName, current.value.profile.real_name ?? ''],
    ['signature', draft.signature, current.value.profile.signature ?? ''],
  ] as const;
  for (const [key, value, savedValue] of fields) {
    if (value !== savedValue) profile[key] = value;
  }
  if (Object.keys(profile).length > 0) body.profile = profile;

  if (Object.keys(body).length === 0) {
    editMode.value = false;
    return;
  }
  saving.value = true;
  try {
    await updateCurrentProfile(body);
    current.value = await getCurrentProfile();
    auth.state.user = current.value;
    fillDraft(current.value);
    editMode.value = false;
    successMessage.value = '资料已保存。';
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) failExpiredSession();
    else errorMessage.value = authErrorMessage(error, 'profile');
  } finally {
    saving.value = false;
  }
}

function chooseAvatar() {
  fileInput.value?.click();
}

function onFileSelected(event: Event) {
  const input = event.currentTarget as HTMLInputElement;
  const file = input.files?.[0];
  input.value = '';
  if (!file) return;
  if (!acceptedAvatarTypes.has(file.type)) {
    errorMessage.value = '头像仅支持 JPEG、PNG、GIF 或 WebP 图片。';
    return;
  }
  if (file.size > maxAvatarBytes) {
    errorMessage.value = '头像文件不能超过 10 MiB。';
    return;
  }
  releasePreview();
  selectedFile.value = file;
  previewUrl.value = URL.createObjectURL(file);
  errorMessage.value = '';
  successMessage.value = '';
}

async function saveAvatar() {
  if (!selectedFile.value || uploading.value) return;
  uploading.value = true;
  errorMessage.value = '';
  successMessage.value = '';
  try {
    await uploadAvatar(selectedFile.value);
    releasePreview();
    selectedFile.value = null;
    await loadProfile();
    successMessage.value = '头像已更新。';
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) failExpiredSession();
    else errorMessage.value = '头像上传失败，请确认图片有效后重试。';
  } finally {
    uploading.value = false;
  }
}

function cancelAvatar() {
  releasePreview();
  selectedFile.value = null;
}

onMounted(() => void loadProfile());
onBeforeUnmount(releasePreview);
</script>

<template>
  <section class="w-full" aria-label="个人资料">
    <LoadingState v-if="loading" />
    <ErrorState v-else-if="loadFailed" />
    <EmptyState v-else-if="!current" title="无法读取账户资料" description="请重新登录后重试。" />
    <article v-else class="rounded-lg bg-surface-card p-8 shadow-sm">
      <h1 class="mb-6 border-b border-surface pb-4 text-3xl font-bold text-surface-900">
        您的信息
      </h1>
      <section class="border-t border-surface py-6" aria-labelledby="avatar-section-title">
        <h2 id="avatar-section-title" class="mb-4 text-xl font-semibold text-surface-700">头像</h2>
        <div class="flex flex-wrap items-center gap-6">
          <img
            v-if="displayedAvatar"
            class="h-24 w-24 rounded-full object-cover"
            :src="displayedAvatar"
            alt="头像预览"
          />
          <div
            v-else
            class="grid h-24 w-24 place-items-center rounded-full bg-surface-100 text-3xl text-surface-500"
            aria-hidden="true"
          >
            <i class="pi pi-user" />
          </div>
          <input
            ref="fileInput"
            type="file"
            accept="image/jpeg,image/png,image/gif,image/webp"
            class="sr-only"
            @change="onFileSelected"
          />
          <div class="flex flex-wrap items-center gap-3">
            <Button
              label="更改头像"
              icon="pi pi-camera"
              :disabled="uploading"
              @click="chooseAvatar"
            />
            <Button
              v-if="selectedFile"
              label="上传头像"
              icon="pi pi-upload"
              :loading="uploading"
              :disabled="uploading"
              @click="saveAvatar"
            />
            <Button
              v-if="selectedFile"
              label="取消"
              severity="secondary"
              text
              :disabled="uploading"
              @click="cancelAvatar"
            />
            <small v-if="selectedFile">{{ selectedFile.name }}</small>
          </div>
        </div>
      </section>

      <Message v-if="successMessage" severity="success" :closable="false" role="status">
        {{ successMessage }}
      </Message>
      <Message v-if="errorMessage" severity="error" :closable="false" role="alert">
        {{ errorMessage }}
      </Message>

      <form class="space-y-6" @submit.prevent="saveProfile">
        <section class="border-t border-surface pt-6" aria-labelledby="profile-information-title">
          <h2 id="profile-information-title" class="mb-4 text-xl font-semibold text-surface-700">
            基本信息
          </h2>
          <div class="grid grid-cols-2 gap-4 max-[768px]:grid-cols-1">
            <div class="flex flex-col gap-2">
              <label for="profile-username">用户名</label>
              <InputText id="profile-username" :model-value="current.username" disabled />
            </div>
            <div class="flex flex-col gap-2">
              <label for="profile-nickname">昵称</label>
              <InputText
                id="profile-nickname"
                v-model="draft.nickname"
                :disabled="!editMode || !hasNicknamePermission || saving"
                :required="editMode && hasNicknamePermission"
                minlength="2"
                maxlength="32"
              />
            </div>
            <div class="flex flex-col gap-2">
              <label for="profile-email">电子邮箱</label>
              <InputText
                id="profile-email"
                v-model="draft.email"
                type="email"
                :disabled="!editMode || saving"
              />
            </div>
            <div class="flex flex-col gap-2">
              <label for="profile-school">学校</label>
              <InputText
                id="profile-school"
                v-model="draft.school"
                :disabled="!editMode || saving"
              />
            </div>
            <div class="flex flex-col gap-2">
              <label for="profile-major">专业</label>
              <InputText id="profile-major" v-model="draft.major" :disabled="!editMode || saving" />
            </div>
            <div class="flex flex-col gap-2">
              <label for="profile-real-name">姓名</label>
              <InputText
                id="profile-real-name"
                v-model="draft.realName"
                :disabled="!editMode || saving"
              />
            </div>
            <div class="flex flex-col gap-2">
              <label for="profile-signature">个人简介</label>
              <Textarea
                id="profile-signature"
                v-model="draft.signature"
                rows="3"
                :disabled="!editMode || saving"
              />
            </div>
          </div>
        </section>
        <section class="border-t border-surface py-6" aria-labelledby="security-section-title">
          <h2 id="security-section-title" class="mb-4 text-xl font-semibold text-surface-700">
            安全设置
          </h2>
          <RouterLink class="text-primary no-underline" to="/change-password">
            修改密码
          </RouterLink>
        </section>
        <div class="flex flex-wrap gap-3">
          <Button
            v-if="!editMode"
            type="button"
            label="编辑资料"
            icon="pi pi-pencil"
            @click="beginEdit"
          />
          <Button
            v-if="editMode"
            type="button"
            label="取消修改"
            severity="secondary"
            :disabled="saving"
            @click="cancelEdit"
          />
          <Button
            v-if="editMode"
            type="submit"
            label="保存更改"
            severity="success"
            icon="pi pi-check"
            :loading="saving"
            :disabled="saving"
          />
        </div>
        <small v-if="editMode && !hasNicknamePermission" class="text-sm text-surface-500">
          当前账号没有修改昵称的权限；其他可编辑资料仍可保存。
        </small>
      </form>
    </article>
  </section>
</template>
