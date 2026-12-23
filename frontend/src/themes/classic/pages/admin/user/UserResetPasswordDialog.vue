<script setup lang="ts">
import Button from 'primevue/button';
import Dialog from 'primevue/dialog';
import InputText from 'primevue/inputtext';

defineProps<{ visible: boolean; mode: 'custom' | 'owner_default'; busy: boolean }>();
const password = defineModel<string>('password', { required: true });
const emit = defineEmits<{
  close: [];
  save: [];
  changeMode: ['custom' | 'owner_default'];
}>();
</script>

<template>
  <Dialog
    :visible="visible"
    header="重设密码"
    modal
    :closable="!busy"
    :closeOnEscape="!busy"
    :draggable="false"
    :style="{ width: 'min(30rem, 94vw)' }"
    @update:visible="!$event && emit('close')"
  >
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
    <div v-else>
      <p>将重置为服务端配置的固定初始密码，用户首次登录须强制修改密码。</p>
      <Button label="使用自定义密码" text :disabled="busy" @click="emit('changeMode', 'custom')" />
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
