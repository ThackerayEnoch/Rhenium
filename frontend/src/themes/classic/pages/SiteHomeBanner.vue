<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import Button from 'primevue/button';
import type { SiteBanner } from '@/features/site/presentation';
import welcomeImage from '../assets/logo.png';

const { banners } = defineProps<{ banners: SiteBanner[] }>();
const rejected = ref<string[]>([]);
const index = ref(0);
const available = computed(() =>
  banners.filter((banner) => !rejected.value.includes(banner.image_url)),
);
const active = computed(() => available.value[index.value]);

watch(
  () => banners,
  () => {
    index.value = 0;
    rejected.value = [];
  },
);

function failed(url: string) {
  rejected.value = [...rejected.value, url];
  index.value = Math.min(index.value, Math.max(0, available.value.length - 1));
}
function move(delta: number) {
  const length = available.value.length;
  if (length > 1) index.value = (index.value + delta + length) % length;
}
</script>

<template>
  <div aria-label="首页展示图">
    <figure v-if="active" :key="active.image_url" class="m-0">
      <component
        :is="active.link_url ? 'a' : 'div'"
        :href="active.link_url || undefined"
        :aria-label="active.link_url ? (active.title ?? '打开展示图链接') : undefined"
        rel="noreferrer noopener"
        class="block rounded-lg focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2"
      >
        <img
          :src="active.image_url"
          :alt="active.title ?? `首页展示图 ${index + 1}`"
          referrerpolicy="no-referrer"
          class="h-64 w-full rounded-lg bg-gray-100 object-cover dark:bg-gray-800"
          @error="failed(active.image_url)"
        />
      </component>
      <figcaption v-if="active.title" class="mt-2 break-words text-sm text-muted-color">
        {{ active.title }}
      </figcaption>
    </figure>
    <img
      v-else
      :src="welcomeImage"
      alt="济南大学在线测评系统"
      class="h-64 w-full rounded-lg bg-gray-100 object-cover dark:bg-gray-800"
    />

    <div v-if="available.length > 1" class="mt-3 flex flex-wrap items-center justify-center gap-2">
      <Button type="button" size="small" severity="secondary" label="上一张" @click="move(-1)" />
      <span class="px-1 text-sm text-muted-color" aria-live="polite"
        >第 {{ index + 1 }} 张，共 {{ available.length }} 张</span
      >
      <Button type="button" size="small" severity="secondary" label="下一张" @click="move(1)" />
    </div>
  </div>
</template>
