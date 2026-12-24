<script setup lang="ts">
import { isAuthHandled } from '@/api/errors';
import { ref } from 'vue';
import { useRouter } from 'vue-router';
import Button from 'primevue/button';
import Password from 'primevue/password';
import { useAuthSession } from '@/features/auth/injection';
import { authErrorMessage } from '@/features/auth/messages';
import { useNotify } from '@/shared/notify';

const auth = useAuthSession();
const router = useRouter();
const notify = useNotify();
const currentPassword = ref('');
const newPassword = ref('');
const confirmPassword = ref('');
const submitting = ref(false);

async function submit() {
  if (submitting.value) return;
  if (newPassword.value !== confirmPassword.value) {
    notify.error('两次输入的新密码不一致。');
    return;
  }
  submitting.value = true;
  try {
    const changed = await auth.changePassword({
      old_password: currentPassword.value,
      new_password: newPassword.value,
    });
    if (!changed) return;
    currentPassword.value = '';
    newPassword.value = '';
    confirmPassword.value = '';
    await router.replace({ path: '/login', query: { passwordChanged: '1' } });
  } catch (error) {
    if (!isAuthHandled(error)) notify.error(authErrorMessage(error, 'password'));
  } finally {
    submitting.value = false;
  }
}
</script>

<template>
  <section class="sm:px-6" aria-label="安全设置">
    <form class="max-w-sm space-y-4" @submit.prevent="submit">
      <div>
        <label for="profile-current-password" class="mb-2 block">当前密码</label>
        <Password
          v-model="currentPassword"
          input-id="profile-current-password"
          autocomplete="current-password"
          toggle-mask
          :feedback="false"
          :disabled="submitting"
          required
          fluid
        />
      </div>
      <div>
        <label for="profile-new-password" class="mb-2 block">新密码</label>
        <Password
          v-model="newPassword"
          input-id="profile-new-password"
          autocomplete="new-password"
          toggle-mask
          :feedback="false"
          :disabled="submitting"
          required
          fluid
        />
      </div>
      <div>
        <label for="profile-confirm-password" class="mb-2 block">确认新密码</label>
        <Password
          v-model="confirmPassword"
          input-id="profile-confirm-password"
          autocomplete="new-password"
          toggle-mask
          :feedback="false"
          :disabled="submitting"
          required
          fluid
        />
      </div>
      <Button
        type="submit"
        label="修改密码"
        icon="pi pi-lock"
        severity="warning"
        :loading="submitting"
      />
    </form>
  </section>
</template>
