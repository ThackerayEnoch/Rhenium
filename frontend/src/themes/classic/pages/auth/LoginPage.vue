<script setup lang="ts">
import { ref } from 'vue';
import { useRouter } from 'vue-router';
import Button from 'primevue/button';
import Dialog from 'primevue/dialog';
import InputGroup from 'primevue/inputgroup';
import InputGroupAddon from 'primevue/inputgroupaddon';
import InputText from 'primevue/inputtext';
import Password from 'primevue/password';
import { useLoginForm } from '@/features/auth/forms';
import { useSiteName } from '@/features/site/sitePresentation';

const router = useRouter();
const siteName = useSiteName();
const { username, password, submitting, allowRegister, allowLegacyLogin, submit, legacyLogin } =
  useLoginForm();
const helpVisible = ref(false);
</script>

<template>
  <div
    class="flex min-h-screen items-center justify-center h-full w-full"
    aria-labelledby="login-title"
  >
    <div class="bg-surface-50 dark:bg-surface-900 w-full max-w-md p-6 rounded-lg shadow-md">
      <h2 id="login-title" class="text-2xl font-bold text-center mb-6">欢迎来到 {{ siteName }}!</h2>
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
      <form @submit.prevent="submit">
        <div class="mb-4">
          <InputGroup>
            <InputGroupAddon>
              <i class="pi pi-user"></i>
            </InputGroupAddon>
            <InputText
              id="login-username"
              name="username"
              v-model="username"
              placeholder="用户名(学号)"
              aria-label="用户名"
              autocomplete="username"
              spellcheck="false"
              required
              :disabled="!!submitting"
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
              name="password"
              v-model="password"
              placeholder="密码"
              aria-label="密码"
              :input-props="{ autocomplete: 'current-password' }"
              :feedback="false"
              toggleMask
              :disabled="!!submitting"
              required
              class="w-full"
            />
          </InputGroup>
        </div>
        <Button
          label="登录"
          class="w-full p-button-primary"
          :loading="submitting === 'password'"
          :disabled="!!submitting"
          type="submit"
        />
        <Button
          v-if="allowRegister"
          label="注册新账户"
          class="w-full mt-2 p-button-secondary"
          :disabled="!!submitting"
          type="button"
          @click="router.push('/register')"
        />
        <Button
          v-if="allowLegacyLogin"
          label="通过旧系统登录"
          class="w-full mt-2 p-button-secondary"
          :loading="submitting === 'legacy'"
          :disabled="!!submitting"
          type="button"
          @click="legacyLogin"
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
        请使用您的 {{ siteName }} 账户登录。
      </p>
      <p v-if="allowLegacyLogin" class="mb-2">
        如果您已有旧系统账户，请先登录旧系统，再点击「通过旧系统登录」。
      </p>
      <p v-if="allowRegister">如果您还没有 {{ siteName }} 账户，可以选择「注册新账户」。</p>
    </div>
    <template #footer>
      <Button label="关闭" class="p-button-text" @click="helpVisible = false" />
    </template>
  </Dialog>
</template>
