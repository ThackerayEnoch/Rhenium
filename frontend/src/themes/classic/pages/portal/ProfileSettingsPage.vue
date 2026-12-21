<script setup lang="ts">
import { ref } from 'vue';
import { useRouter } from 'vue-router';
import Button from 'primevue/button';
import Card from 'primevue/card';
import TabMenu from 'primevue/tabmenu';
import ProfileHeader from '@/themes/classic/components/ProfileHeader.vue';
import InputText from 'primevue/inputtext';
import Message from 'primevue/message';
import Textarea from 'primevue/textarea';
import EmptyState from '@/shared/EmptyState.vue';
import ErrorState from '@/shared/ErrorState.vue';
import LoadingState from '@/shared/LoadingState.vue';
import { useProfileSettings } from '@/features/portal/profile';

const {
  current,
  loading,
  loadFailed,
  editMode,
  saving,
  uploading,
  errorMessage,
  successMessage,
  selectedFile,
  draft,
  hasNicknamePermission,
  displayedAvatar,
  profileBlocked,
  avatarBlocked,
  policyFailed,
  policyPending,
  retryPolicy,
  beginEdit,
  cancelEdit,
  saveProfile,
  selectAvatar,
  saveAvatar,
  cancelAvatar,
} = useProfileSettings();
const fileInput = ref<HTMLInputElement | null>(null);
const router = useRouter();
const menuItems = [
  { label: '基本信息' },
  { label: '安全设置', command: () => router.push('/change-password') },
];

function chooseAvatar() {
  fileInput.value?.click();
}

function onFileSelected(event: Event) {
  const input = event.currentTarget as HTMLInputElement;
  const file = input.files?.[0];
  input.value = '';
  if (file) selectAvatar(file);
}
</script>

<template>
  <LoadingState v-if="loading" />
  <ErrorState v-else-if="loadFailed" />
  <EmptyState v-else-if="!current" title="无法读取账户资料" description="请重新登录后重试。" />
  <Card v-else class="w-full mx-auto shadow-lg" aria-label="个人资料">
    <!-- 头部区域增强 -->
    <template #title>
      <ProfileHeader :profile="current" :avatar-url="displayedAvatar" avatar-alt="头像预览" />
    </template>
    <template #content>
      <!-- 导航菜单 -->
      <TabMenu :model="menuItems" class="mb-8" />
      <!-- 基本信息区域 -->
      <Message v-if="successMessage" severity="success" :closable="false" role="status">
        {{ successMessage }}
      </Message>
      <Message v-if="errorMessage" severity="error" :closable="false" role="alert">
        {{ errorMessage }}
      </Message>
      <div aria-live="polite">
        <div v-if="policyFailed" class="mb-3 flex flex-wrap items-center gap-2">
          <p id="profile-policy-error" class="text-sm text-muted-color">
            暂时无法读取个人操作设置。
          </p>
          <Button
            type="button"
            label="重试读取设置"
            aria-describedby="profile-policy-error"
            text
            size="small"
            :disabled="policyPending"
            @click="retryPolicy"
          />
        </div>
      </div>

      <form @submit.prevent="saveProfile">
        <section class="space-y-6 px-6" aria-label="基本信息">
          <div class="grid grid-cols-2 gap-6">
            <div>
              <label class="block text-gray-600 mb-2" for="profile-nickname">昵称</label>
              <InputText
                class="w-full"
                id="profile-nickname"
                v-model="draft.nickname"
                :disabled="!editMode || !hasNicknamePermission || saving"
                :required="editMode && hasNicknamePermission"
                minlength="2"
                maxlength="32"
              />
            </div>
            <div>
              <label class="block text-gray-600 mb-2" for="profile-email">电子邮箱</label>
              <InputText
                class="w-full"
                id="profile-email"
                v-model="draft.email"
                type="email"
                :disabled="!editMode || saving"
              />
            </div>
            <div>
              <label class="block text-gray-600 mb-2" for="profile-username">用户名</label>
              <InputText
                class="w-full"
                id="profile-username"
                :model-value="current.username"
                disabled
              />
            </div>
            <div>
              <label class="block text-gray-600 mb-2" for="profile-school">学校</label>
              <InputText
                class="w-full"
                id="profile-school"
                v-model="draft.school"
                :disabled="!editMode || saving"
              />
            </div>
            <div>
              <label class="block text-gray-600 mb-2" for="profile-major">专业</label>
              <InputText
                class="w-full"
                id="profile-major"
                v-model="draft.major"
                :disabled="!editMode || saving"
              />
            </div>
            <div>
              <label class="block text-gray-600 mb-2" for="profile-real-name">姓名</label>
              <InputText
                class="w-full"
                id="profile-real-name"
                v-model="draft.realName"
                :disabled="!editMode || saving"
              />
            </div>
            <div>
              <label class="block text-gray-600 mb-2" for="profile-signature">个人简介</label>
              <Textarea
                class="w-full"
                id="profile-signature"
                v-model="draft.signature"
                rows="3"
                :disabled="!editMode || saving"
              />
            </div>
          </div>
          <input
            ref="fileInput"
            type="file"
            accept="image/jpeg,image/png,image/gif,image/webp"
            class="sr-only"
            :disabled="avatarBlocked || uploading"
            @change="onFileSelected"
          />
          <div class="flex flex-wrap items-center gap-3">
            <Button
              type="button"
              label="更改头像"
              icon="pi pi-camera"
              :disabled="uploading || avatarBlocked"
              @click="chooseAvatar"
            />
            <Button
              type="button"
              v-if="selectedFile"
              label="上传头像"
              icon="pi pi-upload"
              :loading="uploading"
              :disabled="uploading || avatarBlocked"
              @click="saveAvatar"
            />
            <Button
              type="button"
              v-if="selectedFile"
              label="取消"
              severity="secondary"
              text
              :disabled="uploading"
              @click="cancelAvatar"
            />
            <small v-if="selectedFile">{{ selectedFile.name }}</small>
          </div>
          <p
            v-if="avatarBlocked && errorMessage !== '当前暂不允许上传头像。'"
            class="text-sm text-muted-color"
          >
            当前暂不允许上传头像。
          </p>
          <div class="flex gap-4 justify-end">
            <Button
              v-if="!editMode"
              type="button"
              label="编辑资料"
              icon="pi pi-pencil"
              :disabled="profileBlocked"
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
              :disabled="saving || profileBlocked"
            />
          </div>
          <p
            v-if="profileBlocked && errorMessage !== '当前暂不允许修改个人资料。'"
            class="text-sm text-muted-color"
          >
            当前暂不允许修改个人资料。
          </p>
          <small v-if="editMode && !hasNicknamePermission" class="text-sm text-surface-500">
            当前账号没有修改昵称的权限；其他可编辑资料仍可保存。
          </small>
        </section>
      </form>
    </template>
  </Card>
</template>
