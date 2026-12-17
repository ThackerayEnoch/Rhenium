<script setup lang="ts">
import { computed, ref } from 'vue';
import { RouterLink, useRouter } from 'vue-router';
import Button from 'primevue/button';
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
  <section class="auth-page" aria-labelledby="password-title">
    <div class="auth-card">
      <p class="eyebrow">账户安全</p>
      <h1 id="password-title">{{ firstChange ? '设置登录密码' : '修改密码' }}</h1>
      <Message v-if="auth.state.status === 'error'" severity="warn" :closable="false">
        无法确认登录状态。请重试；网络错误不会被当作已退出登录。
        <Button label="重试" severity="secondary" text @click="retrySession" />
      </Message>
      <Message v-if="firstChange" severity="info" :closable="false">
        此账户尚未设置个人密码。设置后将保持当前登录状态。
      </Message>
      <Message v-if="successMessage" severity="success" :closable="false" role="status">
        {{ successMessage }}
      </Message>
      <Message v-if="errorMessage" severity="error" :closable="false" role="alert">
        {{ errorMessage }}
      </Message>
      <form class="auth-form" @submit.prevent="submit">
        <div v-if="!firstChange" class="auth-field">
          <label for="old-password">当前密码</label>
          <Password
            inputId="old-password"
            v-model="currentPassword"
            autocomplete="current-password"
            :feedback="false"
            toggleMask
            fluid
            required
            :disabled="submitting"
          />
        </div>
        <div class="auth-field">
          <label for="new-password">新密码</label>
          <Password
            inputId="new-password"
            v-model="newPassword"
            autocomplete="new-password"
            :feedback="false"
            toggleMask
            fluid
            required
            :disabled="submitting"
          />
        </div>
        <div class="auth-field">
          <label for="confirm-new-password">确认新密码</label>
          <Password
            inputId="confirm-new-password"
            v-model="confirmPassword"
            autocomplete="new-password"
            :feedback="false"
            toggleMask
            fluid
            required
            :disabled="submitting"
          />
        </div>
        <Button
          type="submit"
          :label="firstChange ? '设置密码' : '更新密码'"
          :loading="submitting"
          :disabled="submitting || auth.state.status === 'error'"
        />
      </form>
      <p class="auth-links"><RouterLink to="/">返回首页</RouterLink></p>
    </div>
  </section>
</template>
