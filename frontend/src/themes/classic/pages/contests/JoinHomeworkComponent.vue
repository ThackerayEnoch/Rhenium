<script setup lang="ts">
import { computed, watch } from 'vue';
import Button from 'primevue/button';
import InputText from 'primevue/inputtext';
import { useNotify } from '@/shared/notify';
import { useSiteName } from '@/features/site/sitePresentation';

const siteName = useSiteName();

const props = defineProps<{
  title: string;
  publicContest: boolean;
  hasPassword: boolean;
  authenticated: boolean;
  isloading: boolean;
  failure: string;
}>();
const password = defineModel<string>('password', { required: true });
const emit = defineEmits<{ join: [] }>();
const iconClass = computed(() => ({
  'pi pi-globe text-green-400': props.publicContest || !props.hasPassword,
  'pi pi-lock text-red-400': !props.publicContest && props.hasPassword,
}));
const notify = useNotify();
watch(
  () => props.failure,
  (message) => {
    if (message) notify.error('错误', message);
  },
);
function submitPassword() {
  if (props.isloading || (props.authenticated && props.hasPassword && !password.value)) return;
  emit('join');
}
watch(
  () => props.hasPassword,
  (needed) => {
    if (needed) notify.warn('该比赛受保护，需要验证密码。');
  },
  { immediate: true },
);
</script>

<template>
  <div class="w-full h-full flex justify-center items-center p-4">
    <div class="max-w-xl w-full bg-white dark:bg-gray-800 rounded-2xl shadow-lg transition-all">
      <div class="p-8 space-y-6">
        <!-- 动态图标 -->
        <div class="flex justify-center">
          <i :class="iconClass" class="text-7xl animate-pulse"></i>
        </div>

        <!-- 标题 -->
        <h2 class="text-2xl font-bold text-center text-gray-800 dark:text-white">
          <i class="pi pi-trophy mr-2 text-primary-500"></i>
          {{ props.title }}
        </h2>

        <!-- 认证区域 -->
        <div class="space-y-4">
          <!-- 公开竞赛 -->
          <div v-if="props.publicContest || !props.hasPassword" class="text-center">
            <p class="text-gray-600 mb-4">
              {{ props.publicContest ? '该比赛对所有人开放' : '该比赛受保护但无需密码' }}
            </p>
            <Button
              label="立即加入"
              :loading="isloading"
              icon="pi pi-arrow-right"
              class="w-full bg-primary-500 hover:bg-primary-600"
              @click="submitPassword"
            />
          </div>

          <!-- 保护竞赛 -->
          <div v-else class="space-y-4">
            <div class="space-y-4">
              <InputText
                v-model="password"
                autocomplete="off"
                placeholder="请输入竞赛访问密码"
                :feedback="false"
                type="password"
                class="w-full"
              />

              <Button
                label="验证加入"
                :loading="isloading"
                icon="pi pi-lock-open"
                :disabled="(authenticated && !password) || isloading"
                class="w-full bg-primary-500 hover:bg-primary-600"
                @click="submitPassword"
              />
            </div>
          </div>
        </div>

        <!-- 底部信息 -->
        <div class="pt-4 border-t border-gray-100 dark:border-gray-700">
          <p class="text-sm text-center text-gray-500">
            <i class="pi pi-info-circle mr-2"></i>
            {{ siteName }}
          </p>
        </div>
      </div>
    </div>
  </div>
</template>
<style scoped>
:deep(.p-inputtext) {
  @apply rounded-xl py-3 border-gray-200 hover:border-primary-300 focus:border-primary-500;
}

:deep(.p-message) {
  @apply rounded-xl border-0 bg-orange-50 text-orange-700;
}

:deep(.p-button) {
  @apply rounded-xl px-8 py-3 transition-all;
}
</style>
