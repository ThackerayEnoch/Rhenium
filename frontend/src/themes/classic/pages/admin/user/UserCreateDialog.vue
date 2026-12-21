<script setup lang="ts">
import Button from 'primevue/button';
import DatePicker from 'primevue/datepicker';
import Dialog from 'primevue/dialog';
import InputText from 'primevue/inputtext';
import type { useAdminUsers } from '@/features/admin/users';

defineProps<{
  visible: boolean;
  form: ReturnType<typeof useAdminUsers>['form'];
  busy: boolean;
  error: string;
}>();
const expireTime = defineModel<Date | null>('expireTime', { required: true });
const emit = defineEmits<{ close: []; save: [] }>();
</script>

<template>
  <Dialog
    :visible="visible"
    @update:visible="!$event && emit('close')"
    header="新建用户"
    :style="{ width: 'min(520px, 95vw)' }"
    :modal="true"
  >
    <div class="p-fluid space-y-4">
      <!-- 用户名 -->
      <div class="field grid items-center">
        <label class="col-fixed font-medium text-gray-600" style="width: 90px"
          >用户名 <span class="text-red-500">*</span></label
        >
        <div class="col">
          <InputText
            v-model="form.username"
            class="w-full"
            placeholder="输入用户名"
            aria-label="用户名"
          />
        </div>
      </div>

      <!-- 密码 -->
      <div class="field grid items-center">
        <label class="col-fixed font-medium text-gray-600" style="width: 90px"
          >密码 <span class="text-red-500">*</span></label
        >
        <div class="col">
          <InputText
            v-model="form.password"
            type="password"
            autocomplete="new-password"
            class="w-full"
            aria-label="密码"
          />
        </div>
      </div>

      <!-- 昵称 -->
      <div class="field grid items-center">
        <label class="col-fixed font-medium text-gray-600" style="width: 90px">昵称</label>
        <div class="col">
          <InputText v-model="form.nickname" class="w-full" placeholder="输入显示名称" />
        </div>
      </div>

      <!-- 邮箱 -->
      <div class="field grid items-center">
        <label class="col-fixed font-medium text-gray-600" style="width: 90px">邮箱</label>
        <div class="col">
          <InputText
            v-model="form.email"
            class="w-full"
            placeholder="name@example.com"
            type="email"
          />
        </div>
      </div>

      <!-- 专业 -->
      <div class="field grid items-center">
        <label class="col-fixed font-medium text-gray-600" style="width: 90px">专业</label>
        <div class="col">
          <InputText v-model="form.major" class="w-full" placeholder="输入专业全称" />
        </div>
      </div>
      <div class="field grid items-center">
        <label class="col-fixed font-medium text-gray-600" style="width: 90px">过期时间</label>
        <div class="col">
          <DatePicker v-model="expireTime" />
        </div>
      </div>
    </div>

    <p v-if="error" role="alert">{{ error }}</p>
    <template #footer>
      <div class="flex justify-end gap-2">
        <Button
          label="取消"
          @click="emit('close')"
          :disabled="busy"
          class="p-button-text text-gray-500 hover:bg-gray-100"
        />
        <Button
          label="创建用户"
          :loading="busy"
          :disabled="!form.username.trim() || !form.password"
          class="bg-blue-500 hover:bg-blue-600 border-blue-500"
          icon="pi pi-user-plus"
          @click="emit('save')"
        />
      </div>
    </template>
  </Dialog>
</template>
