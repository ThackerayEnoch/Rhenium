<script setup lang="ts">
import { RouterLink, useRouter } from 'vue-router';
import Button from 'primevue/button';
import InputGroup from 'primevue/inputgroup';
import InputGroupAddon from 'primevue/inputgroupaddon';
import InputText from 'primevue/inputtext';
import Password from 'primevue/password';
import { useRegisterForm } from '@/features/auth/forms';
import { useSiteName } from '@/features/site/sitePresentation';

const router = useRouter();
const siteName = useSiteName();
const {
  username,
  nickname,
  email,
  studentNo,
  password,
  confirmPassword,
  submitting,
  success,
  registrationClosed,
  registrationOpen,
  studentNoRequired,
  policyFailed,
  policyPending,
  retryPolicy,
  submit,
} = useRegisterForm();
</script>

<template>
  <section
    class="flex min-h-screen items-center justify-center p-4"
    aria-labelledby="register-title"
  >
    <div class="w-full max-w-lg rounded-lg bg-surface-50 p-6 dark:bg-surface-900 shadow-md">
      <h1
        class="mb-6 text-center text-2xl font-bold leading-snug text-surface-900 dark:text-surface-0"
        id="register-title"
      >
        创建 {{ siteName }} 账户
      </h1>
      <p v-if="registrationOpen" class="-mt-2 mb-6 text-center text-sm">注册以继续</p>
      <div aria-live="polite">
        <div v-if="!success && policyFailed" class="mb-3 flex flex-wrap items-center gap-2">
          <Button
            type="button"
            label="重试读取设置"
            text
            size="small"
            :disabled="policyPending"
            @click="retryPolicy"
          />
        </div>
      </div>
      <template v-if="registrationClosed && !success">
        <p class="mb-6 text-center">当前暂不开放注册。</p>
        <Button label="返回登录" class="w-full" @click="router.push('/login')" />
      </template>
      <form v-else-if="!success && registrationOpen" class="block" @submit.prevent="submit">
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
              :placeholder="studentNoRequired ? '学号（必填）' : '学号（选填）'"
              aria-label="学号"
              :required="studentNoRequired"
              :aria-describedby="studentNoRequired ? 'register-student-required' : undefined"
              :disabled="submitting"
            />
          </InputGroup>
          <p v-if="studentNoRequired" id="register-student-required" class="mt-1 text-sm">
            学号为必填项。
          </p>
        </div>
        <Button
          type="submit"
          label="注册"
          class="w-full"
          :loading="submitting"
          :disabled="submitting"
        />
      </form>
      <Button v-else-if="success" label="前往登录" class="w-full" @click="router.push('/login')" />
      <p v-if="!registrationClosed || success" class="mt-4 text-center text-surface-500">
        <RouterLink to="/login">返回登录</RouterLink>
      </p>
    </div>
  </section>
</template>
