<script setup lang="ts">
import { computed, ref } from 'vue';
import { RouterLink, useRouter } from 'vue-router';
import Button from 'primevue/button';
import InputGroup from 'primevue/inputgroup';
import InputGroupAddon from 'primevue/inputgroupaddon';
import Message from 'primevue/message';
import Password from 'primevue/password';
import { authErrorMessage } from '@/features/auth/messages';
import { useAuthSession } from '@/features/auth/injection';

const auth = useAuthSession();
const router = useRouter();
const currentPassword = ref('');
const newPassword = ref('');
const confirmPassword = ref('');
const submitting = ref(false);
const errorMessage = ref('');
const successMessage = ref('');
const firstChange = computed(() => auth.state.user?.password_initialized === false);

async function retrySession() {
  await auth.initialize(true);
  if (auth.state.status === 'anonymous') await router.replace('/login');
}

async function submit() {
  if (submitting.value) return;
  errorMessage.value = '';
  successMessage.value = '';
  if (newPassword.value !== confirmPassword.value) {
    errorMessage.value = '两次输入的新密码不一致。';
    return;
  }
  submitting.value = true;
  try {
    if (firstChange.value) {
      await auth.firstPassword({ new_password: newPassword.value });
      successMessage.value = '密码已设置。当前登录状态保持有效。';
      newPassword.value = '';
      confirmPassword.value = '';
    } else {
      await auth.changePassword({
        old_password: currentPassword.value,
        new_password: newPassword.value,
      });
      currentPassword.value = '';
      newPassword.value = '';
      confirmPassword.value = '';
      await router.replace({ path: '/login', query: { passwordChanged: '1' } });
    }
  } catch (error) {
    errorMessage.value = authErrorMessage(error, 'password');
  } finally {
    submitting.value = false;
  }
}
</script>

<template>
  <section
    class="flex min-h-screen items-center justify-center p-4"
    aria-labelledby="password-title"
  >
    <div class="w-full max-w-md rounded-lg bg-surface-50 p-6 shadow-md">
      <h1
        class="mb-6 text-center text-2xl font-bold leading-snug text-surface-900"
        id="password-title"
      >
        Rhenium 账户密码修改
      </h1>
      <Message v-if="auth.state.status === 'error'" severity="warn" :closable="false">
        无法确认登录状态。请重试；网络错误不会被当作已退出登录。
        <Button label="重试" severity="secondary" text @click="retrySession" />
      </Message>
      <p v-if="firstChange" class="-mt-2 mb-4 text-center text-surface-600">
        首次登录请设置新密码，设置后会保持当前登录状态。
      </p>
      <Message v-if="successMessage" severity="success" :closable="false" role="status">
        {{ successMessage }}
      </Message>
      <Message v-if="errorMessage" severity="error" :closable="false" role="alert">
        {{ errorMessage }}
      </Message>
      <form class="block" @submit.prevent="submit">
        <div v-if="!firstChange" class="mb-4">
          <InputGroup>
            <InputGroupAddon><i class="pi pi-key" aria-hidden="true" /></InputGroupAddon>
            <Password
              inputId="old-password"
              v-model="currentPassword"
              placeholder="当前密码"
              aria-label="当前密码"
              autocomplete="current-password"
              :feedback="false"
              toggleMask
              required
              :disabled="submitting"
            />
          </InputGroup>
        </div>
        <div class="mb-4">
          <InputGroup>
            <InputGroupAddon><i class="pi pi-key" aria-hidden="true" /></InputGroupAddon>
            <Password
              inputId="new-password"
              v-model="newPassword"
              placeholder="新密码"
              aria-label="新密码"
              autocomplete="new-password"
              :feedback="false"
              toggleMask
              required
              :disabled="submitting"
            />
          </InputGroup>
        </div>
        <div class="mb-8">
          <InputGroup>
            <InputGroupAddon><i class="pi pi-check-circle" aria-hidden="true" /></InputGroupAddon>
            <Password
              inputId="confirm-new-password"
              v-model="confirmPassword"
              placeholder="确认新密码"
              aria-label="确认新密码"
              autocomplete="new-password"
              :feedback="false"
              toggleMask
              required
              :disabled="submitting"
            />
          </InputGroup>
        </div>
        <Button
          type="submit"
          label="修改密码"
          class="w-full"
          :loading="submitting"
          :disabled="submitting || auth.state.status === 'error'"
        />
      </form>
      <p class="mt-4 text-center text-surface-500"><RouterLink to="/">返回首页</RouterLink></p>
    </div>
  </section>
</template>
