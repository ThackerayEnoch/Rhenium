<script setup lang="ts">
import { ref } from 'vue';
import { RouterLink, useRoute, useRouter } from 'vue-router';
import Button from 'primevue/button';
import InputText from 'primevue/inputtext';
import Message from 'primevue/message';
import Password from 'primevue/password';
import { authErrorMessage } from '@/features/auth/messages';
import { safeReturnPath } from '@/features/auth/session';
import { useAuthSession } from '@/features/auth/injection';

const auth = useAuthSession();
const route = useRoute();
const router = useRouter();
const username = ref('');
const password = ref('');
const submitting = ref(false);
const errorMessage = ref('');
const passwordChanged = route.query.passwordChanged === '1';

async function submit() {
  if (submitting.value) return;
  errorMessage.value = '';
  if (!username.value.trim() || !password.value) {
    errorMessage.value = '请输入用户名和密码。';
    return;
  }
  submitting.value = true;
  try {
    await auth.login({ username: username.value.trim(), password: password.value });
    password.value = '';
    await router.replace(safeReturnPath(route.query.redirect) ?? '/');
  } catch (error) {
    errorMessage.value = authErrorMessage(error, 'login');
  } finally {
    submitting.value = false;
  }
}
</script>

<template>
  <section class="auth-page" aria-labelledby="login-title">
    <div class="auth-card">
      <p class="eyebrow">RHENIUM ONLINE JUDGE</p>
      <h1 id="login-title">登录</h1>
      <p class="auth-description">登录后继续使用 Rhenium 在线评测系统。</p>
      <Message v-if="passwordChanged" severity="success" :closable="false" role="status"
        >密码已更新，请使用新密码登录。</Message
      >
      <Message v-if="errorMessage" severity="error" :closable="false" role="alert">
        {{ errorMessage }}
      </Message>
      <form class="auth-form" @submit.prevent="submit">
        <div class="auth-field">
          <label for="login-username">用户名</label>
          <InputText
            id="login-username"
            v-model="username"
            autocomplete="username"
            :disabled="submitting"
            required
          />
        </div>
        <div class="auth-field">
          <label for="login-password">密码</label>
          <Password
            inputId="login-password"
            v-model="password"
            autocomplete="current-password"
            :feedback="false"
            toggleMask
            :disabled="submitting"
            fluid
            required
          />
        </div>
        <Button type="submit" label="登录" :loading="submitting" :disabled="submitting" />
      </form>
      <p class="auth-links">还没有账户？ <RouterLink to="/register">注册</RouterLink></p>
    </div>
  </section>
</template>
