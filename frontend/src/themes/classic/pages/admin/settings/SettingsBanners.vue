<script setup lang="ts">
import { ref } from 'vue';
import Button from 'primevue/button';
import FileUpload, { type FileUploadUploaderEvent } from 'primevue/fileupload';
import InputText from 'primevue/inputtext';
import type { components } from '@/api/generated/schema';
import { resolveSiteImageUrl, safeSiteImage, safeSiteLink } from '@/features/site/presentation';

type Banner = components['schemas']['Banner'];
type HomeBanners = components['schemas']['HomeBanners'];
const { value, editable, busy } = defineProps<{
  value: HomeBanners;
  editable: boolean;
  busy: boolean;
}>();
const emit = defineEmits<{ change: [value: HomeBanners]; upload: [file: File, index: number] }>();
const failed = ref<string[]>([]);
const pickers = new Map<number, unknown>();

function patch(index: number, fields: Partial<Banner>) {
  emit('change', {
    items: value.items.map((item, position) =>
      position === index ? { ...item, ...fields } : item,
    ),
  });
}
function add() {
  if (value.items.length < 20) emit('change', { items: [...value.items, { image_url: '' }] });
}
function remove(index: number) {
  emit('change', { items: value.items.filter((_, position) => index !== position) });
}
function move(index: number, direction: number) {
  const items = [...value.items];
  const adjacent = index + direction;
  const item = items[index];
  const neighbor = items[adjacent];
  if (!item || !neighbor) return;
  items[index] = neighbor;
  items[adjacent] = item;
  emit('change', { items });
}
function upload(event: FileUploadUploaderEvent, index: number) {
  const file = Array.isArray(event.files) ? event.files[0] : event.files;
  if (file) emit('upload', file, index);
  const picker = pickers.get(index);
  // PrimeVue custom uploads leave the chosen file in the basic picker.
  if (
    picker &&
    typeof picker === 'object' &&
    'clear' in picker &&
    typeof picker.clear === 'function'
  ) {
    picker.clear();
  }
}
function preview(url: string) {
  return failed.value.includes(url) ? null : resolveSiteImageUrl(url);
}
</script>

<template>
  <div class="grid min-w-0 gap-4">
    <p v-if="!value.items.length" class="text-sm text-muted-color">
      暂无 Banner，首页将显示默认欢迎图。
    </p>
    <ol v-else class="m-0 grid min-w-0 list-none gap-4 p-0">
      <li
        v-for="(item, index) in value.items"
        :key="index"
        class="grid min-w-0 gap-3 rounded-lg border border-surface-200 p-3 dark:border-surface-700"
      >
        <div class="flex min-w-0 flex-wrap items-baseline justify-between gap-2">
          <h3 class="min-w-0 break-all font-semibold">
            第 {{ index + 1 }} 张<template v-if="item.title"> · {{ item.title }}</template>
          </h3>
          <div v-if="editable" class="flex min-w-0 flex-wrap gap-1">
            <Button
              type="button"
              size="small"
              text
              severity="secondary"
              label="上移"
              :aria-label="`上移第 ${index + 1} 张`"
              :disabled="index === 0"
              @click="move(index, -1)"
            />
            <Button
              type="button"
              size="small"
              text
              severity="secondary"
              label="下移"
              :aria-label="`下移第 ${index + 1} 张`"
              :disabled="index === value.items.length - 1"
              @click="move(index, 1)"
            />
            <Button
              type="button"
              size="small"
              text
              severity="danger"
              label="移除"
              :aria-label="`移除第 ${index + 1} 张`"
              @click="remove(index)"
            />
          </div>
        </div>
        <div class="grid min-w-0 gap-3 md:grid-cols-[minmax(0,1fr)_minmax(0,2fr)]">
          <div class="min-w-0">
            <img
              v-if="preview(item.image_url)"
              :src="preview(item.image_url) ?? undefined"
              :alt="item.title || `第 ${index + 1} 张图片预览`"
              referrerpolicy="no-referrer"
              class="h-28 w-full rounded bg-surface-100 object-cover dark:bg-surface-800"
              @error="failed.push(item.image_url)"
            />
            <p
              v-else
              class="rounded bg-surface-100 p-3 text-sm text-muted-color dark:bg-surface-800"
            >
              暂无可用图片预览
            </p>
          </div>
          <div class="grid min-w-0 gap-3">
            <div class="grid min-w-0 gap-1">
              <label :for="`settings-banner-image-${index}`" class="text-sm font-medium"
                >图片地址</label
              >
              <InputText
                :id="`settings-banner-image-${index}`"
                :model-value="item.image_url"
                :maxlength="255"
                class="w-full min-w-0"
                @update:model-value="patch(index, { image_url: $event ?? '' })"
              />
              <p
                v-if="item.image_url && !safeSiteImage(item.image_url)"
                class="text-sm text-red-700 dark:text-red-300"
              >
                图片地址不可用
              </p>
            </div>
            <div class="grid min-w-0 gap-1">
              <label :for="`settings-banner-title-${index}`" class="text-sm font-medium"
                >标题</label
              >
              <InputText
                :id="`settings-banner-title-${index}`"
                :model-value="item.title ?? ''"
                class="w-full min-w-0"
                @update:model-value="patch(index, { title: $event || null })"
              />
            </div>
            <div class="grid min-w-0 gap-1">
              <label :for="`settings-banner-link-${index}`" class="text-sm font-medium"
                >跳转地址</label
              >
              <InputText
                :id="`settings-banner-link-${index}`"
                :model-value="item.link_url ?? ''"
                class="w-full min-w-0"
                @update:model-value="patch(index, { link_url: $event || null })"
              />
              <p
                v-if="item.link_url && !safeSiteLink(item.link_url)"
                class="text-sm text-red-700 dark:text-red-300"
              >
                跳转地址不可用
              </p>
            </div>
            <div v-if="editable" class="grid min-w-0 gap-1">
              <FileUpload
                :ref="
                  (instance) => (instance ? pickers.set(index, instance) : pickers.delete(index))
                "
                mode="basic"
                :auto="true"
                customUpload
                chooseLabel="上传图片"
                accept="image/png,image/jpeg,image/webp,image/gif"
                :disabled="!editable || busy"
                :chooseButtonProps="{ 'aria-label': `上传第 ${index + 1} 张图片` }"
                @uploader="upload($event, index)"
              />
            </div>
          </div>
        </div>
      </li>
    </ol>
    <div v-if="editable" class="flex min-w-0 flex-wrap items-center gap-2">
      <Button
        type="button"
        label="添加 Banner"
        severity="secondary"
        :disabled="value.items.length >= 20"
        @click="add"
      />
      <span class="text-sm text-muted-color">{{ value.items.length }} / 20 张</span>
    </div>
  </div>
</template>
