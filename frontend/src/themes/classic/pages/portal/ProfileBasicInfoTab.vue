<script setup lang="ts">
import { computed, ref } from 'vue';
import Avatar from 'primevue/avatar';
import Button from 'primevue/button';
import InputText from 'primevue/inputtext';
import Textarea from 'primevue/textarea';
import type { CurrentUser, PublicProfile } from '@/features/portal/api';
import { useProfileSettings } from '@/features/portal/profile';
import AvatarCropDialog from './AvatarCropDialog.vue';

const props = defineProps<{ profile: PublicProfile; avatarUrl?: string | null }>();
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

const avatarInitial = computed(() => {
  const trimmed = props.profile.nickname.trim();
  return trimmed ? Array.from(trimmed)[0]?.toUpperCase() : undefined;
});

function openFilePicker() {
  fileInput.value?.click();
}

function onFileSelected(event: Event) {
  const input = event.currentTarget;
  if (!(input instanceof HTMLInputElement)) return;
  const file = input.files?.[0];
  input.value = '';
  if (file) selectAvatar(file);
}
</script>

<template>
  <div
    v-if="policyFailed"
    class="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-amber-200 bg-amber-50/70 px-3.5 py-2.5 text-xs text-amber-800 dark:border-amber-900/60 dark:bg-amber-950/40 dark:text-amber-300"
  >
    <span class="flex items-center gap-2">
      <i class="pi pi-exclamation-triangle" aria-hidden="true" />
      暂时无法读取个人操作策略设置
    </span>
    <Button
      label="重试读取设置"
      type="button"
      text
      size="small"
      severity="secondary"
      :disabled="policyPending"
      @click="retryPolicy"
    />
  </div>

  <form v-if="editing" class="space-y-4" @submit.prevent="saveProfile">
    <div class="grid gap-4 sm:grid-cols-2">
      <div>
        <label for="profile-nickname" class="mb-1.5 block text-xs font-semibold text-color">
          昵称
        </label>
        <InputText
          id="profile-nickname"
          v-model="draft.nickname"
          class="w-full"
          :disabled="!hasNicknamePermission || saving"
          :required="hasNicknamePermission"
          minlength="2"
          maxlength="32"
        />
        <small v-if="!hasNicknamePermission" class="mt-1 block text-xs text-muted-color">
          当前账号没有修改昵称的权限。
        </small>
      </div>
      <div>
        <label for="profile-school" class="mb-1.5 block text-xs font-semibold text-color">
          学校
        </label>
        <InputText id="profile-school" v-model="draft.school" class="w-full" :disabled="saving" />
      </div>
      <div>
        <label for="profile-real-name" class="mb-1.5 block text-xs font-semibold text-color">
          姓名
        </label>
        <InputText
          id="profile-real-name"
          v-model="draft.real_name"
          class="w-full"
          :disabled="saving"
        />
      </div>
      <div>
        <label for="profile-email" class="mb-1.5 block text-xs font-semibold text-color">
          电子邮箱
        </label>
        <InputText
          id="profile-email"
          v-model="draft.email"
          class="w-full"
          type="email"
          :disabled="saving"
        />
      </div>
      <div class="sm:col-span-2">
        <label for="profile-signature" class="mb-1.5 block text-xs font-semibold text-color">
          个人简介
        </label>
        <Textarea
          id="profile-signature"
          v-model="draft.signature"
          class="w-full"
          rows="3"
          :disabled="saving"
        />
      </div>
    </div>
    <div
      class="flex flex-wrap justify-end gap-2.5 border-t border-surface-200/80 pt-4 dark:border-surface-800"
    >
      <Button
        type="button"
        label="取消修改"
        severity="secondary"
        outlined
        size="small"
        :disabled="saving"
        @click="cancelEdit"
      />
      <Button
        type="submit"
        label="保存更改"
        icon="pi pi-check"
        severity="success"
        size="small"
        :loading="saving"
        :disabled="busy || profileBlocked"
      />
    </div>
  </form>

  <!-- Avatar & Edit Action Strip -->
  <div
    class="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-surface-200/80 bg-surface-50/70 p-4 dark:border-surface-800 dark:bg-surface-800/35"
  >
    <div class="flex min-w-0 items-center gap-3">
      <input
        ref="fileInput"
        type="file"
        accept="image/jpeg,image/png,image/gif,image/webp"
        hidden
        :disabled="busy || avatarBlocked"
        @change="onFileSelected"
      />
      <Avatar
        :image="avatarUrl ?? undefined"
        :label="avatarUrl ? undefined : avatarInitial"
        :icon="avatarUrl || avatarInitial ? undefined : 'pi pi-user'"
        shape="circle"
        aria-hidden="true"
        class="!h-10 !w-10 shrink-0 !bg-emerald-500/10 !text-sm font-semibold !text-emerald-700 dark:!bg-emerald-400/15 dark:!text-emerald-300"
      />
      <div class="min-w-0">
        <p class="text-sm font-semibold text-color">头像与资料操作</p>
        <p class="break-words text-xs text-muted-color">
          支持 JPEG、PNG、GIF 或 WebP，选择后可自由拖动缩放裁剪（不超过 10 MiB）
        </p>
      </div>
    </div>

    <div class="flex flex-wrap items-center gap-2">
      <Button
        type="button"
        label="更改头像"
        icon="pi pi-camera"
        severity="secondary"
        outlined
        size="small"
        :disabled="busy || avatarBlocked"
        @click="openFilePicker"
      />
      <Button
        v-if="!editing"
        type="button"
        label="编辑资料"
        icon="pi pi-pencil"
        size="small"
        :disabled="busy || profileBlocked"
        @click="beginEdit"
      />
    </div>
  </div>

  <AvatarCropDialog
    v-if="selectedFile && previewUrl"
    visible
    :preview-url="previewUrl"
    :file="selectedFile"
    :user-id="profile.id"
    :uploading="uploading"
    :disabled="busy || avatarBlocked"
    @cancel="cancelAvatar"
    @reselect="openFilePicker"
    @confirm="(croppedFile) => saveAvatar(croppedFile)"
  />
</template>
