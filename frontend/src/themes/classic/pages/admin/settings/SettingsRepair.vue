<script setup lang="ts">
import Button from 'primevue/button';

defineProps<{
  raw: unknown;
  value: unknown;
  revision: string;
  issues: readonly string[];
  canEdit: boolean;
  disabled: boolean;
  error?: string;
}>();
defineEmits<{ confirm: [] }>();
</script>

<template>
  <section
    aria-label="异常配置"
    class="grid min-w-0 gap-3 rounded-lg border border-orange-300 p-3 dark:border-orange-700"
  >
    <h3 class="font-semibold">版本 {{ revision }} 含异常配置</h3>
    <ul class="list-disc break-all pl-5 text-sm">
      <li v-for="(issue, index) in issues" :key="index">{{ issue }}</li>
    </ul>
    <div class="grid min-w-0 gap-3 xl:grid-cols-2">
      <div class="min-w-0">
        <h4 class="text-sm font-medium">原始配置</h4>
        <pre
          class="m-0 whitespace-pre-wrap break-all rounded bg-surface-100 p-2 text-xs dark:bg-surface-800"
          aria-label="原始配置"
          >{{ JSON.stringify(raw, null, 2) }}</pre>
      </div>
      <div v-if="canEdit" class="min-w-0">
        <h4 class="text-sm font-medium">本次提交的修复值</h4>
        <pre
          class="m-0 whitespace-pre-wrap break-all rounded bg-surface-100 p-2 text-xs dark:bg-surface-800"
          aria-label="本次提交的修复值"
          >{{ JSON.stringify(value, null, 2) }}</pre>
      </div>
    </div>
    <template v-if="canEdit">
      <p class="text-sm">确认后，本次修复值将替换该版本的原始配置。</p>
      <p v-if="error" role="status" class="text-sm text-red-700 dark:text-red-300">{{ error }}</p>
      <Button
        type="button"
        class="w-fit"
        label="确认修复并保存"
        :disabled="disabled"
        @click="$emit('confirm')"
      />
    </template>
  </section>
</template>
