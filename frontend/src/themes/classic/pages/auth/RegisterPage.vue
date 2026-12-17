<script setup lang="ts">
import { ref } from 'vue';
import { RouterLink, useRouter } from 'vue-router';
import Button from 'primevue/button';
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
  <section class="auth-page" aria-labelledby="register-title">
    <div class="auth-card">
      <p class="eyebrow">RHENIUM ONLINE JUDGE</p>
      <h1 id="register-title">创建账户</h1>
      <Message v-if="success" severity="success" :closable="false" role="status">
        注册成功。请使用新账户登录。
      </Message>
      <Message v-if="errorMessage" severity="error" :closable="false" role="alert">
        {{ errorMessage }}
      </Message>
      <form v-if="!success" class="auth-form" @submit.prevent="submit">
        <div class="auth-field">
          <label for="register-username">用户名 <span aria-hidden="true">*</span></label>
          <InputText
            id="register-username"
            v-model="username"
            autocomplete="username"
            required
            :disabled="submitting"
          />
        </div>
        <div class="auth-field">
          <label for="register-nickname">昵称</label>
          <InputText
            id="register-nickname"
            v-model="nickname"
            autocomplete="nickname"
            :disabled="submitting"
          />
        </div>
        <div class="auth-field">
          <label for="register-email">邮箱</label>
          <InputText
            id="register-email"
            v-model="email"
            type="email"
            autocomplete="email"
            :disabled="submitting"
          />
        </div>
        <div class="auth-field">
          <label for="register-student-no">学号（如需）</label>
          <InputText id="register-student-no" v-model="studentNo" :disabled="submitting" />
        </div>
        <div class="auth-field">
          <label for="register-password">密码 <span aria-hidden="true">*</span></label>
          <Password
            inputId="register-password"
            v-model="password"
            autocomplete="new-password"
            :feedback="false"
            toggleMask
            fluid
            required
            :disabled="submitting"
          />
        </div>
        <div class="auth-field">
          <label for="register-confirm-password">确认密码 <span aria-hidden="true">*</span></label>
          <Password
            inputId="register-confirm-password"
            v-model="confirmPassword"
            autocomplete="new-password"
            :feedback="false"
            toggleMask
            fluid
            required
            :disabled="submitting"
          />
        </div>
        <Button type="submit" label="注册" :loading="submitting" :disabled="submitting" />
      </form>
      <Button v-else label="前往登录" @click="router.push('/login')" />
      <p class="auth-links"><RouterLink to="/login">返回登录</RouterLink></p>
    </div>
  </section>
</template>
