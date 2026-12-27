<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from 'vue';
import Button from 'primevue/button';
import Dialog from 'primevue/dialog';
import InputText from 'primevue/inputtext';

const props = defineProps<{
  visible: boolean;
  mode: 'custom' | 'owner_default';
  busy: boolean;
  defaultPassword: string | null;
  defaultPasswordLoading: boolean;
  defaultPasswordError: string;
}>();
const password = defineModel<string>('password', { required: true });
const emit = defineEmits<{
  close: [];
  save: [];
  changeMode: ['custom' | 'owner_default'];
  revealDefaultPassword: [];
  hideDefaultPassword: [];
  copyDefaultPassword: [];
}>();

const passwordBox = ref<HTMLElement | null>(null);
const passwordEl = ref<HTMLElement | null>(null);

function wipePasswordDom() {
  if (passwordEl.value) {
    passwordEl.value.textContent = '';
    passwordEl.value.remove();
    passwordEl.value = null;
  }
  if (passwordBox.value) {
    passwordBox.value.textContent = '';
    passwordBox.value.remove();
    passwordBox.value = null;
  }
}

watch(
  () => [props.visible, props.defaultPassword] as const,
  ([visible, value]) => {
    if (!visible || value === null) {
      wipePasswordDom();
    }
  },
  { flush: 'sync' },
);

onBeforeUnmount(wipePasswordDom);
</script>

<template>
  <Dialog
    :visible="visible"
    header="重设密码"
    modal
    :closable="!busy"
    :closeOnEscape="!busy"
    :draggable="false"
    :style="{ width: 'min(32rem, 94vw)' }"
    @update:visible="!$event && emit('close')"
  >
    <div class="grid gap-3">
      <div v-if="mode === 'custom'" class="grid gap-2">
        <label for="new-user-password">新密码</label>
        <InputText
          id="new-user-password"
          v-model="password"
          type="password"
          autocomplete="new-password"
          :disabled="busy"
        />
      </div>
      <div v-else class="grid gap-2">
        <p class="m-0 text-sm text-color">
          将重置为服务端配置的固定初始密码，用户首次登录须强制修改密码。
        </p>
        <div>
          <Button
            label="使用自定义密码"
            text
            size="small"
            :disabled="busy"
            @click="emit('changeMode', 'custom')"
          />
        </div>
      </div>

      <div
        class="rounded-lg border border-surface-200 bg-surface-50/70 p-3 dark:border-surface-700 dark:bg-surface-800/50"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <span class="text-xs font-medium text-muted-color">服务端默认密码</span>
          <Button
            v-if="defaultPassword === null"
            label="查看默认密码"
            icon="pi pi-eye"
            severity="secondary"
            outlined
            size="small"
            :loading="defaultPasswordLoading"
            :disabled="busy || defaultPasswordLoading"
            @click="emit('revealDefaultPassword')"
          />
          <div v-else class="flex flex-wrap items-center gap-1.5">
            <Button
              label="复制"
              aria-label="复制默认密码"
              icon="pi pi-copy"
              severity="secondary"
              outlined
              size="small"
              :disabled="busy"
              @click="emit('copyDefaultPassword')"
            />
            <Button
              label="隐藏默认密码"
              icon="pi pi-eye-slash"
              severity="secondary"
              text
              size="small"
              :disabled="busy"
              @click="emit('hideDefaultPassword')"
            />
          </div>
        </div>

        <div
          v-if="visible && defaultPassword !== null"
          ref="passwordBox"
          class="mt-2 rounded-md border border-surface-200 bg-surface-0 px-3 py-2 dark:border-surface-700 dark:bg-surface-900"
        >
          <code
            ref="passwordEl"
            data-testid="default-password-value"
            class="select-all break-all font-mono text-sm font-medium text-color"
          >
            {{ defaultPassword }}
          </code>
        </div>

        <p
          v-else-if="defaultPasswordError"
          role="alert"
          class="mt-2 mb-0 text-xs text-red-600 dark:text-red-400"
        >
          {{ defaultPasswordError }}
        </p>
      </div>
    </div>

    <template #footer>
      <div class="flex w-full flex-wrap items-center justify-between gap-2">
        <Button label="取消" severity="secondary" text :disabled="busy" @click="emit('close')" />
        <div class="flex flex-wrap gap-2">
          <Button
            label="设置为初始密码"
            severity="secondary"
            outlined
            :disabled="busy || mode === 'owner_default'"
            @click="emit('changeMode', 'owner_default')"
          />
          <Button
            label="确认修改"
            :loading="busy"
            :disabled="busy || (mode === 'custom' && !password)"
            @click="emit('save')"
          />
        </div>
      </div>
    </template>
  </Dialog>
</template>
