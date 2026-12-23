<script setup lang="ts">
import { ref } from 'vue';
import Button from 'primevue/button';
import InputText from 'primevue/inputtext';
import Textarea from 'primevue/textarea';
import type { CurrentUser, PublicProfile } from '@/features/portal/api';
import { useProfileSettings } from '@/features/portal/profile';

const props = defineProps<{ profile: PublicProfile }>();
const emit = defineEmits<{ updated: [user: CurrentUser] }>();
const editing = defineModel<boolean>('editing', { required: true });
const {
  saving,
  uploading,
  busy,
  selectedFile,
  previewUrl,
  draft,
  hasNicknamePermission,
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
} = useProfileSettings(
  () => props.profile,
  editing,
  (user) => emit('updated', user),
);

const fileInput = ref<HTMLInputElement>();

function onFileSelected(event: Event) {
  const input = event.currentTarget;
  if (!(input instanceof HTMLInputElement)) return;
  const file = input.files?.[0];
  input.value = '';
  if (file) selectAvatar(file);
}
</script>

<template>
  <Button
    v-if="policyFailed"
    label="重试读取设置"
    type="button"
    text
    size="small"
    :disabled="policyPending"
    @click="retryPolicy"
  />
  <form v-if="editing" class="space-y-4" @submit.prevent="saveProfile">
    <div class="grid gap-4 sm:grid-cols-2">
      <div>
        <label for="profile-nickname" class="mb-2 block">昵称</label>
        <InputText
          id="profile-nickname"
          v-model="draft.nickname"
          class="w-full"
          :disabled="!hasNicknamePermission || saving"
          :required="hasNicknamePermission"
          minlength="2"
          maxlength="32"
        />
        <small v-if="!hasNicknamePermission" class="text-surface-600 dark:text-surface-300">
          当前账号没有修改昵称的权限。
        </small>
      </div>
      <div>
        <label for="profile-school" class="mb-2 block">学校</label>
        <InputText id="profile-school" v-model="draft.school" class="w-full" :disabled="saving" />
      </div>
      <div>
        <label for="profile-real-name" class="mb-2 block">姓名</label>
        <InputText
          id="profile-real-name"
          v-model="draft.real_name"
          class="w-full"
          :disabled="saving"
        />
      </div>
      <div>
        <label for="profile-email" class="mb-2 block">电子邮箱</label>
        <InputText
          id="profile-email"
          v-model="draft.email"
          class="w-full"
          type="email"
          :disabled="saving"
        />
      </div>
      <div class="sm:col-span-2">
        <label for="profile-signature" class="mb-2 block">个人简介</label>
        <Textarea
          id="profile-signature"
          v-model="draft.signature"
          class="w-full"
          rows="3"
          :disabled="saving"
        />
      </div>
    </div>
    <div class="flex flex-wrap justify-end gap-3">
      <Button
        type="button"
        label="取消修改"
        severity="secondary"
        :disabled="saving"
        @click="cancelEdit"
      />
      <Button
        type="submit"
        label="保存更改"
        severity="success"
        :loading="saving"
        :disabled="busy || profileBlocked"
      />
    </div>
  </form>

  <div class="flex flex-wrap items-center gap-3">
    <input
      ref="fileInput"
      type="file"
      accept="image/jpeg,image/png,image/gif,image/webp"
      hidden
      :disabled="busy || avatarBlocked"
      @change="onFileSelected"
    />
    <img
      v-if="previewUrl"
      :src="previewUrl"
      alt="头像预览"
      class="h-10 w-10 rounded-full object-cover"
    />
    <Button
      type="button"
      label="更改头像"
      icon="pi pi-camera"
      :disabled="busy || avatarBlocked"
      @click="fileInput?.click()"
    />
    <template v-if="selectedFile">
      <Button
        type="button"
        label="上传头像"
        icon="pi pi-upload"
        :loading="uploading"
        :disabled="busy || avatarBlocked"
        @click="saveAvatar"
      />
      <Button
        type="button"
        label="取消"
        text
        severity="secondary"
        :disabled="uploading"
        @click="cancelAvatar"
      />
      <small class="max-w-full break-words">{{ selectedFile.name }}</small>
    </template>
    <Button
      v-if="!editing"
      type="button"
      label="编辑资料"
      icon="pi pi-pencil"
      class="sm:ml-auto"
      :disabled="busy || profileBlocked"
      @click="beginEdit"
    />
  </div>
</template>
