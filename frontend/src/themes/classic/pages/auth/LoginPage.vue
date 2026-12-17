<script setup lang="ts">
import { ref } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import Button from 'primevue/button';
import Dialog from 'primevue/dialog';
import InputGroup from 'primevue/inputgroup';
import InputGroupAddon from 'primevue/inputgroupaddon';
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
const helpVisible = ref(false);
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
  <section class="flex min-h-screen items-center justify-center p-4" aria-labelledby="login-title">
    <div class="w-full max-w-md rounded-lg bg-surface-50 p-6 shadow-md">
      <h1
        class="mb-6 text-center text-2xl font-bold leading-snug text-surface-900"
        id="login-title"
      >
        欢迎来到 Rhenium!
      </h1>
      <div class="mb-6 flex items-center justify-center gap-2">
        <p>登录以继续</p>
        <Button
          icon="pi pi-question-circle"
          severity="danger"
          text
          rounded
          aria-label="登录说明"
          @click="helpVisible = true"
        />
      </div>
      <Message v-if="passwordChanged" severity="success" :closable="false" role="status">
        密码已更新，请使用新密码登录。
      </Message>
      <Message v-if="errorMessage" severity="error" :closable="false" role="alert">
        {{ errorMessage }}
      </Message>
      <form class="block" @submit.prevent="submit">
        <div class="mb-4">
          <InputGroup>
            <InputGroupAddon><i class="pi pi-user" aria-hidden="true" /></InputGroupAddon>
            <InputText
              id="login-username"
              v-model="username"
              placeholder="用户名(学号)"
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
              inputId="login-password"
              v-model="password"
              placeholder="密码"
              aria-label="密码"
              autocomplete="current-password"
              :feedback="false"
              toggleMask
              :disabled="submitting"
              required
            />
          </InputGroup>
        </div>
        <Button
          type="submit"
          label="登录"
          class="w-full"
          :loading="submitting"
          :disabled="submitting"
        />
        <Button
          label="注册新账户"
          severity="secondary"
          class="mt-2 w-full"
          :disabled="submitting"
          type="button"
          @click="router.push('/register')"
        />
      </form>
    </div>

    <Dialog
      v-model:visible="helpVisible"
      header="公告"
      modal
      class="legacy-auth-dialog"
      :style="{ width: '90vw', maxWidth: '400px' }"
    >
      <div class="p-4">
        <p>
          如果您还没有 Rhenium 账户，请使用注册入口创建账户。旧系统账户、密码和登录状态不会迁移。
        </p>
      </div>
      <template #footer>
        <Button label="关闭" text @click="helpVisible = false" />
      </template>
    </Dialog>
  </section>
</template>
