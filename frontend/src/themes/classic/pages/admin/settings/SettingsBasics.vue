<script setup lang="ts">
import InputText from 'primevue/inputtext';
import Textarea from 'primevue/textarea';
import type { components } from '@/api/generated/schema';
import SiteFooterText from '@/themes/classic/components/SiteFooterText.vue';

const { value } = defineProps<{ value: components['schemas']['SiteBasic'] }>();
defineEmits<{ change: [value: components['schemas']['SiteBasic']] }>();
</script>

<template>
  <div class="grid min-w-0 gap-4">
    <div class="grid gap-1">
      <label for="settings-site-name" class="font-medium">站点名称（必填）</label>
      <InputText
        id="settings-site-name"
        class="w-full min-w-0"
        :model-value="value.site_name"
        :maxlength="64"
        @update:model-value="$emit('change', { ...value, site_name: $event ?? '' })"
      />
    </div>
    <div class="grid gap-1">
      <label for="settings-site-subtitle" class="font-medium">副标题</label>
      <InputText
        id="settings-site-subtitle"
        class="w-full min-w-0"
        :model-value="value.subtitle ?? ''"
        :maxlength="128"
        @update:model-value="$emit('change', { ...value, subtitle: $event || null })"
      />
      <p v-if="value.subtitle == null" class="text-sm text-muted-color">未配置</p>
    </div>
    <div class="grid gap-1.5">
      <label for="settings-site-footer" class="font-medium">页脚</label>
      <Textarea
        id="settings-site-footer"
        class="w-full min-w-0"
        :model-value="value.footer ?? ''"
        rows="3"
        @update:model-value="$emit('change', { ...value, footer: $event || null })"
      />
      <p class="text-xs text-muted-color">
        支持 Markdown 链接，例如 Powered by
        [Rhenium](https://github.com/ThackerayEnoch/Rhenium)，最多 512 字符（当前
        {{ [...(value.footer ?? '')].length }} / 512）。
      </p>
      <p v-if="value.footer == null" class="text-sm text-muted-color">未配置，将使用默认页脚。</p>
      <div
        v-else
        class="rounded-lg border border-surface-200 bg-surface-50 px-3 py-2 text-sm text-color dark:border-surface-700 dark:bg-surface-800/60"
        data-testid="footer-preview"
      >
        <span class="mr-2 text-xs font-medium text-muted-color">预览：</span>
        <span class="break-words"><SiteFooterText :text="value.footer" /></span>
      </div>
    </div>
  </div>
</template>
