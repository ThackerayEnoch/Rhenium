<script setup lang="ts">
import { isAuthHandled } from '@/api/errors';
import { computed, ref } from 'vue';
import { useRouter } from 'vue-router';
import Button from 'primevue/button';
import Password from 'primevue/password';
import { useAuthSession } from '@/features/auth/injection';
import { authErrorMessage } from '@/features/auth/messages';
import { useNotify } from '@/shared/notify';

const auth = useAuthSession();
const router = useRouter();
const notify = useNotify();
const currentPassword = ref('');
const newPassword = ref('');
const confirmPassword = ref('');
const submitting = ref(false);

const lengthValid = computed(() => newPassword.value.length >= 8 && newPassword.value.length <= 64);
const complexityValid = computed(
  () => /[A-Za-z]/.test(newPassword.value) && /\d/.test(newPassword.value),
);
const noSpacesValid = computed(() => newPassword.value.length > 0 && !/\s/.test(newPassword.value));
const confirmMatches = computed(
  () => newPassword.value.length > 0 && newPassword.value === confirmPassword.value,
);
const showMismatch = computed(
  () => confirmPassword.value.length > 0 && newPassword.value !== confirmPassword.value,
);

const checks = computed(() => [
  { label: '长度在 8–64 个字符之间', passed: lengthValid.value },
  { label: '同时包含字母与数字', passed: complexityValid.value },
  { label: '不包含空格字符', passed: noSpacesValid.value },
  { label: '两次输入的新密码一致', passed: confirmMatches.value },
]);

async function submit() {
  if (submitting.value) return;
  if (newPassword.value !== confirmPassword.value) {
    notify.error('两次输入的新密码不一致。');
    return;
  }
  submitting.value = true;
  try {
    const changed = await auth.changePassword({
      old_password: currentPassword.value,
      new_password: newPassword.value,
    });
    if (!changed) return;
    currentPassword.value = '';
    newPassword.value = '';
    confirmPassword.value = '';
    await router.replace({ path: '/login', query: { passwordChanged: '1' } });
  } catch (error) {
    if (!isAuthHandled(error)) notify.error(authErrorMessage(error, 'password'));
  } finally {
    submitting.value = false;
  }
}
</script>

<template>
  <section class="space-y-5" aria-label="安全设置">
    <div>
      <h2 class="text-base font-semibold text-color">修改登录密码</h2>
      <p class="mt-0.5 text-xs text-muted-color">定期更换高强度密码以保障账号安全</p>
    </div>

    <div class="grid items-start gap-6 md:grid-cols-12">
      <!-- Left 7 cols: Password Change Form -->
      <form class="space-y-4 md:col-span-7" @submit.prevent="submit">
        <div>
          <label
            for="profile-current-password"
            class="mb-1.5 block text-xs font-semibold text-color"
          >
            当前密码
          </label>
          <Password
            v-model="currentPassword"
            input-id="profile-current-password"
            placeholder="请输入当前登录密码"
            autocomplete="current-password"
            toggle-mask
            :feedback="false"
            :disabled="submitting"
            required
            fluid
          />
        </div>

        <div>
          <label for="profile-new-password" class="mb-1.5 block text-xs font-semibold text-color">
            新密码
          </label>
          <Password
            v-model="newPassword"
            input-id="profile-new-password"
            placeholder="请输入 8–64 位新密码"
            autocomplete="new-password"
            toggle-mask
            :feedback="false"
            :disabled="submitting"
            required
            fluid
          />
        </div>

        <div>
          <label
            for="profile-confirm-password"
            class="mb-1.5 block text-xs font-semibold text-color"
          >
            确认新密码
          </label>
          <Password
            v-model="confirmPassword"
            input-id="profile-confirm-password"
            placeholder="请再次输入新密码"
            autocomplete="new-password"
            toggle-mask
            :feedback="false"
            :invalid="showMismatch"
            :disabled="submitting"
            required
            fluid
          />
          <small v-if="showMismatch" class="mt-1 block text-xs text-red-500">
            两次输入的新密码不一致。
          </small>
        </div>

        <div class="pt-1">
          <Button
            type="submit"
            label="修改密码"
            icon="pi pi-lock"
            severity="warn"
            :loading="submitting"
          />
        </div>
      </form>

      <!-- Right 5 cols: Live Password Guidelines & Security Reminder -->
      <div
        class="space-y-3.5 rounded-xl border border-surface-200/80 bg-surface-50/70 p-4 dark:border-surface-800 dark:bg-surface-800/40 md:col-span-5"
      >
        <h3 class="flex items-center gap-2 text-sm font-semibold text-color">
          <i class="pi pi-shield text-emerald-500 dark:text-emerald-400" aria-hidden="true" />
          密码规范与安全提示
        </h3>

        <ul class="space-y-2 text-xs">
          <li
            v-for="item in checks"
            :key="item.label"
            class="flex items-center gap-2 transition-colors"
            :class="
              item.passed
                ? 'font-medium text-emerald-600 dark:text-emerald-400'
                : 'text-muted-color'
            "
          >
            <i
              class="pi text-xs"
              :class="item.passed ? 'pi-check-circle' : 'pi-circle'"
              aria-hidden="true"
            />
            <span>{{ item.label }}</span>
          </li>
        </ul>

        <div
          class="flex items-start gap-2 rounded-lg border border-amber-200/80 bg-amber-50/80 p-3 text-xs leading-relaxed text-amber-800 dark:border-amber-900/60 dark:bg-amber-950/40 dark:text-amber-300"
        >
          <i class="pi pi-info-circle mt-0.5 shrink-0" aria-hidden="true" />
          <span>修改密码成功后，当前登录会话将自动退出并跳转至登录页，请使用新密码重新登录。</span>
        </div>
      </div>
    </div>
  </section>
</template>
