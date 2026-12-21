<script setup lang="ts">
import { RouterLink, useRouter } from 'vue-router';
import Button from 'primevue/button';
import InputGroup from 'primevue/inputgroup';
import InputGroupAddon from 'primevue/inputgroupaddon';
import InputText from 'primevue/inputtext';
import Message from 'primevue/message';
import Password from 'primevue/password';
import { useRegisterForm } from '@/features/auth/forms';

const router = useRouter();
const {
  username,
  nickname,
  email,
  studentNo,
  password,
  confirmPassword,
  submitting,
  errorMessage,
  success,
  registrationClosed,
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
      <div aria-live="polite">
        <div v-if="!success && policyFailed" class="mb-3 flex flex-wrap items-center gap-2">
          <p id="registration-policy-error" class="text-sm text-muted-color">
            暂时无法读取注册设置。
          </p>
          <Button
            type="button"
            label="重试读取设置"
            aria-describedby="registration-policy-error"
            text
            size="small"
            :disabled="policyPending"
            @click="retryPolicy"
          />
        </div>
      </div>
      <Message
        v-if="!success && registrationClosed && !errorMessage"
        severity="warn"
        :closable="false"
        role="status"
      >
        当前暂不开放注册。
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
          :disabled="submitting || registrationClosed"
        />
      </form>
      <Button v-else label="前往登录" class="w-full" @click="router.push('/login')" />
      <p class="mt-4 text-center text-surface-500"><RouterLink to="/login">返回登录</RouterLink></p>
    </div>
  </section>
</template>
