<script setup lang="ts">
import Button from 'primevue/button';
import InputGroup from 'primevue/inputgroup';
import InputGroupAddon from 'primevue/inputgroupaddon';
import Password from 'primevue/password';
import { usePasswordForm } from '@/features/auth/forms';

const {
  newPassword,
  confirmPassword,
  newPasswordError,
  confirmPasswordError,
  submitting,
  restricted,
  cancelFirstChange,
  submit,
} = usePasswordForm();
</script>

<template>
  <div
    class="flex min-h-screen items-center justify-center h-full w-full"
    aria-labelledby="password-title"
  >
    <div class="bg-surface-50 dark:bg-surface-900 w-full max-w-md p-6 rounded-lg shadow-md">
      <h2 id="password-title" class="text-2xl font-bold text-center mb-6">Rhenium 账户密码修改</h2>
      <form @submit.prevent="submit">
        <div class="mb-4">
          <InputGroup>
            <InputGroupAddon><i class="pi pi-key" aria-hidden="true" /></InputGroupAddon>
            <Password
              inputId="new-password"
              name="new_password"
              v-model="newPassword"
              placeholder="新密码（8-64位，含字母和数字）"
              aria-label="新密码"
              :invalid="!!newPasswordError"
              :input-props="{
                autocomplete: 'new-password',
                'aria-describedby': newPasswordError ? 'new-password-error' : undefined,
              }"
              :feedback="false"
              toggleMask
              :disabled="submitting"
              class="w-full"
            />
          </InputGroup>
          <small
            v-if="newPasswordError"
            id="new-password-error"
            class="text-red-500"
            aria-live="polite"
          >
            {{ newPasswordError }}
          </small>
        </div>
        <div class="mb-8">
          <InputGroup>
            <InputGroupAddon><i class="pi pi-check-circle" aria-hidden="true" /></InputGroupAddon>
            <Password
              inputId="confirm-new-password"
              name="confirm_password"
              v-model="confirmPassword"
              placeholder="确认新密码"
              aria-label="确认新密码"
              :invalid="!!confirmPasswordError"
              :input-props="{
                autocomplete: 'new-password',
                'aria-describedby': confirmPasswordError ? 'confirm-password-error' : undefined,
              }"
              :feedback="false"
              toggleMask
              :disabled="submitting"
              class="w-full"
            />
          </InputGroup>
          <small
            v-if="confirmPasswordError"
            id="confirm-password-error"
            class="text-red-500"
            aria-live="polite"
          >
            {{ confirmPasswordError }}
          </small>
        </div>

        <Button
          label="修改密码"
          class="w-full p-button-primary"
          :loading="submitting"
          :disabled="submitting"
          type="submit"
        />
      </form>
      <div v-if="restricted" class="mt-4 text-center">
        <Button
          label="退出登录"
          severity="secondary"
          text
          type="button"
          :disabled="submitting"
          @click="cancelFirstChange"
        />
      </div>
    </div>
  </div>
</template>
