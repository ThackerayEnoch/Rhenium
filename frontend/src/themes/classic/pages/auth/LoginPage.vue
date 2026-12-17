<script setup lang="ts">
import { ref } from 'vue';
import { useRouter } from 'vue-router';
import Button from 'primevue/button';
import Dialog from 'primevue/dialog';
import InputGroup from 'primevue/inputgroup';
import InputGroupAddon from 'primevue/inputgroupaddon';
import InputText from 'primevue/inputtext';
import Message from 'primevue/message';
import Password from 'primevue/password';
import { useLoginForm } from '@/features/auth/forms';

const router = useRouter();
const { username, password, submitting, errorMessage, passwordChanged, submit } = useLoginForm();
const helpVisible = ref(false);
</script>

<template>
  <div
    class="flex min-h-screen items-center justify-center h-full w-full"
    aria-labelledby="login-title"
  >
    <div class="bg-surface-50 dark:bg-surface-900 w-full max-w-md p-6 rounded-lg shadow-md">
      <h2 id="login-title" class="text-2xl font-bold text-center mb-6">欢迎来到 Rhenium!</h2>
      <div class="flex items-center justify-center mb-6 gap-2">
        <h3 class="text-sm text-center">登录以继续</h3>
        <i
          class="pi pi-question-circle text-red-500 cursor-pointer hover:text-red-600 transition-colors"
          style="font-size: 1rem"
          role="button"
          tabindex="0"
          aria-label="登录说明"
          @click="helpVisible = true"
          @keydown.enter.prevent="helpVisible = true"
          @keydown.space.prevent="helpVisible = true"
        ></i>
      </div>
      <Message v-if="passwordChanged" severity="success" :closable="false" role="status">
        密码已更新，请使用新密码登录。
      </Message>
      <Message v-if="errorMessage" severity="error" :closable="false" role="alert">
        {{ errorMessage }}
      </Message>
      <form @submit.prevent="submit">
        <div class="mb-4">
          <InputGroup>
            <InputGroupAddon>
              <i class="pi pi-user"></i>
            </InputGroupAddon>
            <InputText
              id="login-username"
              v-model="username"
              placeholder="用户名(学号)"
              aria-label="用户名"
              autocomplete="username"
              required
              :disabled="submitting"
              class="w-full"
            />
          </InputGroup>
        </div>
        <div class="mb-4">
          <InputGroup>
            <InputGroupAddon>
              <i class="pi pi-lock"></i>
            </InputGroupAddon>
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
              class="w-full"
            />
          </InputGroup>
        </div>
        <Button
          label="登录"
          class="w-full p-button-primary"
          :loading="submitting"
          :disabled="submitting"
          type="submit"
        />
        <Button
          label="注册新账户"
          class="w-full mt-2 p-button-secondary"
          :disabled="submitting"
          type="button"
          @click="router.push('/register')"
        />
      </form>
    </div>
  </div>

  <!-- Dialog for Announcement -->
  <Dialog
    v-model:visible="helpVisible"
    header="公告"
    :modal="true"
    class="w-full max-w-md rounded-lg"
    :style="{ width: '90vw', maxWidth: '400px' }"
  >
    <div class="p-4">
      <p class="text-lg text-gray-700 dark:text-gray-300 mb-2">
        如果您还没有 Rhenium 账户，请使用注册入口创建账户。旧系统账户、密码和登录状态不会迁移。
      </p>
    </div>
    <template #footer>
      <Button label="关闭" class="p-button-text" @click="helpVisible = false" />
    </template>
  </Dialog>
</template>
