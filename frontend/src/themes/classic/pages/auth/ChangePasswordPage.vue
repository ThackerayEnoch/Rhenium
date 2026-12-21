<script setup lang="ts">
import { RouterLink } from 'vue-router';
import Button from 'primevue/button';
import InputGroup from 'primevue/inputgroup';
import InputGroupAddon from 'primevue/inputgroupaddon';
import Message from 'primevue/message';
import Password from 'primevue/password';
import { usePasswordForm } from '@/features/auth/forms';

const {
  auth,
  currentPassword,
  newPassword,
  confirmPassword,
  submitting,
  errorMessage,
  successMessage,
  firstChange,
  restricted,
  cancelFirstChange,
  retrySession,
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
      <Message v-if="auth.state.status === 'error'" severity="warn" :closable="false">
        无法确认登录状态。请重试；网络错误不会被当作已退出登录。
        <Button label="重试" severity="secondary" text @click="retrySession" />
      </Message>
      <p v-if="firstChange" class="-mt-2 mb-4 text-center text-surface-600">
        {{
          restricted
            ? '请更换初始密码，然后使用新密码重新登录。'
            : '首次登录请设置新密码，设置后会保持当前登录状态。'
        }}
      </p>
      <Message v-if="successMessage" severity="success" :closable="false" role="status">
        {{ successMessage }}
      </Message>
      <Message v-if="errorMessage" severity="error" :closable="false" role="alert">
        {{ errorMessage }}
      </Message>
      <form v-if="firstChange" @submit.prevent="submit">
        <!-- 新密码 -->
        <div class="mb-4">
          <InputGroup>
            <InputGroupAddon>
              <i class="pi pi-key"></i>
            </InputGroupAddon>
            <Password
              inputId="new-password"
              v-model="newPassword"
              placeholder="新密码"
              aria-label="新密码"
              autocomplete="new-password"
              :feedback="false"
              toggleMask
              required
              :disabled="submitting"
              class="w-full"
            />
          </InputGroup>
        </div>

        <!-- 确认新密码 -->
        <div class="mb-8">
          <InputGroup>
            <InputGroupAddon>
              <i class="pi pi-check-circle"></i>
            </InputGroupAddon>
            <Password
              inputId="confirm-new-password"
              v-model="confirmPassword"
              placeholder="确认新密码"
              aria-label="确认新密码"
              autocomplete="new-password"
              :feedback="false"
              toggleMask
              required
              :disabled="submitting"
              class="w-full"
            />
          </InputGroup>
        </div>

        <Button
          label="修改密码"
          class="w-full p-button-primary"
          :loading="submitting"
          :disabled="submitting || auth.state.status === 'error'"
          type="submit"
        />
      </form>
      <form v-else @submit.prevent="submit">
        <!-- 修改密码区域 -->
        <section class="space-y-6 px-6">
          <div class="space-y-4">
            <div>
              <label for="old-password" class="block text-gray-600 mb-2">当前密码</label>
              <Password
                inputId="old-password"
                v-model="currentPassword"
                toggleMask
                :feedback="false"
                autocomplete="current-password"
                :disabled="submitting"
                required
              />
            </div>
            <div>
              <label for="new-password" class="block text-gray-600 mb-2">新密码</label>
              <Password
                inputId="new-password"
                v-model="newPassword"
                toggleMask
                :feedback="false"
                autocomplete="new-password"
                :disabled="submitting"
                required
              />
            </div>
            <div>
              <label for="confirm-new-password" class="block text-gray-600 mb-2">确认新密码</label>
              <Password
                inputId="confirm-new-password"
                v-model="confirmPassword"
                toggleMask
                :feedback="false"
                autocomplete="new-password"
                :disabled="submitting"
                required
              />
            </div>
          </div>

          <Button
            label="修改密码"
            :loading="submitting"
            severity="warning"
            icon="pi pi-lock"
            :disabled="submitting || auth.state.status === 'error'"
            type="submit"
          />
        </section>
      </form>
      <p class="mt-4 text-center text-surface-500">
        <Button
          v-if="restricted"
          label="退出登录"
          text
          :disabled="submitting"
          @click="cancelFirstChange"
        />
        <RouterLink v-else to="/">返回首页</RouterLink>
      </p>
    </div>
  </div>
</template>

<style scoped>
/* Match the legacy intrinsic width while keeping the Chinese document language. */
section :deep(.p-password-input) {
  width: 228.5px;
}
</style>
