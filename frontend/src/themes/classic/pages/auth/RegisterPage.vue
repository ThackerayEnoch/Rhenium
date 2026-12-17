<script setup lang="ts">
import { ref } from 'vue';
import { RouterLink, useRouter } from 'vue-router';
import Button from 'primevue/button';
import InputGroup from 'primevue/inputgroup';
import InputGroupAddon from 'primevue/inputgroupaddon';
import InputText from 'primevue/inputtext';
import Message from 'primevue/message';
import Password from 'primevue/password';
import { authErrorMessage } from '@/features/auth/messages';
import { useAuthSession } from '@/features/auth/injection';

const auth = useAuthSession();
const router = useRouter();
const username = ref('');
const nickname = ref('');
const email = ref('');
const studentNo = ref('');
const password = ref('');
const confirmPassword = ref('');
const submitting = ref(false);
const errorMessage = ref('');
const success = ref(false);

async function submit() {
  if (submitting.value || success.value) return;
  errorMessage.value = '';
  if (password.value !== confirmPassword.value) {
    errorMessage.value = '两次输入的密码不一致。';
    return;
  }
  submitting.value = true;
  try {
    await auth.register({
      username: username.value.trim(),
      password: password.value,
      ...(nickname.value.trim() ? { nickname: nickname.value.trim() } : {}),
      ...(email.value.trim() ? { email: email.value.trim() } : {}),
      ...(studentNo.value.trim() ? { student_no: studentNo.value.trim() } : {}),
    });
    password.value = '';
    confirmPassword.value = '';
    success.value = true;
  } catch (error) {
    errorMessage.value = authErrorMessage(error, 'register');
  } finally {
    submitting.value = false;
  }
}
</script>

<template>
  <section
    class="flex min-h-screen items-center justify-center p-4"
    aria-labelledby="register-title"
  >
    <div class="w-full max-w-lg rounded-lg bg-surface-50 p-6 shadow-md">
      <h1
        class="mb-6 text-center text-2xl font-bold leading-snug text-surface-900"
        id="register-title"
      >
        创建 Rhenium 账户
      </h1>
      <p class="-mt-2 mb-6 text-center text-sm">注册以继续</p>
      <Message v-if="success" severity="success" :closable="false" role="status">
        注册成功。请使用新账户登录。
      </Message>
      <Message v-if="errorMessage" severity="error" :closable="false" role="alert">
        {{ errorMessage }}
      </Message>
      <form v-if="!success" class="block" @submit.prevent="submit">
        <div class="mb-4">
          <InputGroup>
            <InputGroupAddon><i class="pi pi-user" aria-hidden="true" /></InputGroupAddon>
            <InputText
              id="register-username"
              v-model="username"
              placeholder="用户名"
              aria-label="用户名"
              autocomplete="username"
              required
              :disabled="submitting"
            />
          </InputGroup>
        </div>
        <div class="mb-4">
          <InputGroup>
            <InputGroupAddon><i class="pi pi-lock" aria-hidden="true" /></InputGroupAddon>
            <Password
              inputId="register-password"
              v-model="password"
              placeholder="密码"
              aria-label="密码"
              autocomplete="new-password"
              :feedback="false"
              toggleMask
              required
              :disabled="submitting"
            />
          </InputGroup>
        </div>
        <div class="mb-4">
          <InputGroup>
            <InputGroupAddon><i class="pi pi-check-circle" aria-hidden="true" /></InputGroupAddon>
            <Password
              inputId="register-confirm-password"
              v-model="confirmPassword"
              placeholder="确认密码"
              aria-label="确认密码"
              autocomplete="new-password"
              :feedback="false"
              toggleMask
              required
              :disabled="submitting"
            />
          </InputGroup>
        </div>
        <div class="mb-4">
          <InputGroup>
            <InputGroupAddon><i class="pi pi-id-card" aria-hidden="true" /></InputGroupAddon>
            <InputText
              id="register-nickname"
              v-model="nickname"
              placeholder="昵称（选填）"
              aria-label="昵称"
              autocomplete="nickname"
              :disabled="submitting"
            />
          </InputGroup>
        </div>
        <div class="mb-4">
          <InputGroup>
            <InputGroupAddon><i class="pi pi-envelope" aria-hidden="true" /></InputGroupAddon>
            <InputText
              id="register-email"
              v-model="email"
              type="email"
              placeholder="邮箱（选填）"
              aria-label="邮箱"
              autocomplete="email"
              :disabled="submitting"
            />
          </InputGroup>
        </div>
        <div class="mb-4">
          <InputGroup>
            <InputGroupAddon><i class="pi pi-hashtag" aria-hidden="true" /></InputGroupAddon>
            <InputText
              id="register-student-no"
              v-model="studentNo"
              placeholder="学号（如需）"
              aria-label="学号"
              :disabled="submitting"
            />
          </InputGroup>
        </div>
        <Button
          type="submit"
          label="注册"
          class="w-full"
          :loading="submitting"
          :disabled="submitting"
        />
      </form>
      <Button v-else label="前往登录" class="w-full" @click="router.push('/login')" />
      <p class="mt-4 text-center text-surface-500"><RouterLink to="/login">返回登录</RouterLink></p>
    </div>
  </section>
</template>
