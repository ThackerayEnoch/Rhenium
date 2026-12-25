<script setup lang="ts">
import { computed } from 'vue';
import Button from 'primevue/button';
import InputGroup from 'primevue/inputgroup';
import InputGroupAddon from 'primevue/inputgroupaddon';
import Password from 'primevue/password';
import { usePasswordForm } from '@/features/auth/forms';
import { useSiteName } from '@/features/site/sitePresentation';

const siteName = useSiteName();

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

const checks = computed(() => [
  {
    label: '长度 8–64 位',
    passed: newPassword.value.length >= 8 && newPassword.value.length <= 64,
  },
  {
    label: '包含字母与数字',
    passed: /[A-Za-z]/.test(newPassword.value) && /\d/.test(newPassword.value),
  },
  {
    label: '不含空格',
    passed: newPassword.value.length > 0 && !/\s/.test(newPassword.value),
  },
]);
</script>

<template>
  <div
    class="flex min-h-screen w-full items-center justify-center px-4 py-10"
    aria-labelledby="password-title"
  >
    <div
      class="w-full max-w-md rounded-2xl border border-surface-200 bg-surface-0 p-6 shadow-sm dark:border-surface-800 dark:bg-surface-900 sm:p-7"
    >
      <div class="mb-6 flex flex-col items-center text-center">
        <div
          class="mb-3 flex h-11 w-11 items-center justify-center rounded-xl bg-emerald-500/10 text-emerald-600 dark:bg-emerald-400/15 dark:text-emerald-400"
          aria-hidden="true"
        >
          <i class="pi pi-shield text-xl" />
        </div>
        <h2 id="password-title" class="text-xl font-bold tracking-tight text-color">
          {{ siteName }} 账户密码修改
        </h2>
        <p class="mt-1 text-xs text-muted-color">请设置一个新的高强度密码以完成登录</p>
      </div>

      <form class="space-y-4" @submit.prevent="submit">
        <div>
          <label for="new-password" class="mb-1.5 block text-xs font-semibold text-color">
            新密码
          </label>
          <InputGroup>
            <InputGroupAddon><i class="pi pi-key" aria-hidden="true" /></InputGroupAddon>
            <Password
              v-model="newPassword"
              input-id="new-password"
              name="new_password"
              placeholder="新密码（8-64位，含字母和数字）"
              aria-label="新密码"
              :invalid="!!newPasswordError"
              :input-props="{
                autocomplete: 'new-password',
                'aria-describedby': newPasswordError ? 'new-password-error' : undefined,
              }"
              :feedback="false"
              toggle-mask
              :disabled="submitting"
              fluid
            />
          </InputGroup>
          <small
            v-if="newPasswordError"
            id="new-password-error"
            class="mt-1 block text-xs text-red-500"
            aria-live="polite"
          >
            {{ newPasswordError }}
          </small>
        </div>

        <div>
          <label for="confirm-new-password" class="mb-1.5 block text-xs font-semibold text-color">
            确认新密码
          </label>
          <InputGroup>
            <InputGroupAddon><i class="pi pi-check-circle" aria-hidden="true" /></InputGroupAddon>
            <Password
              v-model="confirmPassword"
              input-id="confirm-new-password"
              name="confirm_password"
              placeholder="确认新密码"
              aria-label="确认新密码"
              :invalid="!!confirmPasswordError"
              :input-props="{
                autocomplete: 'new-password',
                'aria-describedby': confirmPasswordError ? 'confirm-password-error' : undefined,
              }"
              :feedback="false"
              toggle-mask
              :disabled="submitting"
              fluid
            />
          </InputGroup>
          <small
            v-if="confirmPasswordError"
            id="confirm-password-error"
            class="mt-1 block text-xs text-red-500"
            aria-live="polite"
          >
            {{ confirmPasswordError }}
          </small>
        </div>

        <div
          class="flex flex-wrap gap-x-4 gap-y-1.5 rounded-xl border border-surface-200/80 bg-surface-50/70 px-3.5 py-2.5 text-xs dark:border-surface-800 dark:bg-surface-800/40"
        >
          <span
            v-for="item in checks"
            :key="item.label"
            class="inline-flex items-center gap-1.5"
            :class="
              item.passed
                ? 'font-medium text-emerald-600 dark:text-emerald-400'
                : 'text-muted-color'
            "
          >
            <i
              class="pi text-[11px]"
              :class="item.passed ? 'pi-check-circle' : 'pi-circle'"
              aria-hidden="true"
            />
            {{ item.label }}
          </span>
        </div>

        <Button
          label="修改密码"
          icon="pi pi-lock"
          class="w-full"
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
          size="small"
          type="button"
          :disabled="submitting"
          @click="cancelFirstChange"
        />
      </div>
    </div>
  </div>
</template>
