<script setup lang="ts">
import Button from 'primevue/button';
import type { compareSettings } from '@/features/admin/systemSettings/values';

defineProps<{
  latestRevision?: string;
  differences: ReturnType<typeof compareSettings>;
  busy: boolean;
  canConfirm: boolean;
}>();
defineEmits<{ reread: []; confirm: [] }>();

function display(value: unknown) {
  if (value == null || value === '') return '未配置';
  if (typeof value === 'boolean') return value ? '开启' : '关闭';
  return typeof value === 'string' ? value : JSON.stringify(value, null, 2);
}
</script>

<template>
  <section
    aria-label="保存冲突"
    class="grid min-w-0 gap-3 rounded-lg border border-orange-300 p-3 dark:border-orange-700"
  >
    <h3 class="font-semibold">设置已在其他会话中更新</h3>
    <p class="text-sm" role="status" v-if="busy && !latestRevision">正在重读服务器版本…</p>
    <p v-else-if="latestRevision" class="break-words text-sm text-muted-color">
      已读取版本 {{ latestRevision }}。确认后保留本次编辑，未编辑字段沿用服务器值。
    </p>
    <div v-if="latestRevision">
      <ul v-if="differences.length" class="grid min-w-0 gap-2">
        <li
          v-for="change in differences"
          :key="change.field"
          class="min-w-0 rounded border border-surface-200 p-2 dark:border-surface-700"
        >
          <h4 class="font-medium">{{ change.label }}</h4>
          <dl class="mt-1 grid min-w-0 gap-2 text-sm md:grid-cols-2">
            <div class="min-w-0">
              <dt class="text-muted-color">服务器</dt>
              <dd class="whitespace-pre-wrap break-all">{{ display(change.saved) }}</dd>
            </div>
            <div class="min-w-0">
              <dt class="text-muted-color">草稿</dt>
              <dd class="whitespace-pre-wrap break-all">{{ display(change.mine) }}</dd>
            </div>
          </dl>
          <p class="mt-1 text-sm font-medium">
            {{ change.keepsMine ? '确认后采用草稿' : '确认后采用服务器值' }}
          </p>
        </li>
      </ul>
      <p v-else class="text-sm">各字段相同，服务器已更新版本。</p>
    </div>
    <div class="flex min-w-0 flex-wrap gap-2">
      <Button
        type="button"
        severity="secondary"
        label="重读服务器版本"
        :disabled="busy"
        @click="$emit('reread')"
      />
      <Button
        v-if="latestRevision && canConfirm"
        type="button"
        label="确认并再次保存"
        :disabled="busy"
        @click="$emit('confirm')"
      />
    </div>
  </section>
</template>
