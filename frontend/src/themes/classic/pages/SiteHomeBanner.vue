<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { RouterLink } from 'vue-router';
import Carousel from 'primevue/carousel';
import { safeSiteLink, type SiteBanner } from '@/features/site/presentation';
import welcomeImage from '../assets/logo.png';

const { banners } = defineProps<{ banners: SiteBanner[] }>();
const rejected = ref<string[]>([]);
const available = computed(() =>
  banners.filter((banner) => !rejected.value.includes(banner.image_url)),
);
const carouselKey = computed(() => available.value.map((banner) => banner.image_url).join('|'));

watch(
  () => banners,
  () => {
    rejected.value = [];
  },
);

function failed(url: string) {
  if (!rejected.value.includes(url)) {
    rejected.value = [...rejected.value, url];
  }
}

function safeHref(href: string | null | undefined): string | null {
  return safeSiteLink(href);
}

function isInternalLink(href: string | null | undefined): href is string {
  const safe = safeHref(href);
  return !!safe && safe.startsWith('/');
}
</script>

<template>
  <div aria-label="首页展示图" class="min-w-0">
    <Carousel
      v-if="available.length"
      :key="carouselKey"
      :value="available"
      :num-visible="1"
      :num-scroll="1"
      :show-navigators="false"
      :show-indicators="available.length > 1"
      :circular="available.length > 1"
      :autoplay-interval="available.length > 1 ? 5000 : 0"
      :pt="{
        root: { class: 'min-w-0' },
        contentContainer: { class: 'min-w-0' },
        indicatorList: { class: '!mt-3 !gap-2 !p-0' },
        indicatorButton: { class: '!h-2.5 !w-2.5 !rounded-full transition-all' },
      }"
    >
      <template #item="slotProps">
        <figure
          class="m-0 overflow-hidden rounded-xl border border-surface-200 bg-surface-50 dark:border-surface-800 dark:bg-surface-900"
        >
          <RouterLink
            v-if="isInternalLink(slotProps.data.link_url)"
            :to="safeHref(slotProps.data.link_url)!"
            :aria-label="slotProps.data.title ?? '打开展示图链接'"
            class="block focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2"
          >
            <img
              :src="slotProps.data.image_url"
              :alt="slotProps.data.title ?? `首页展示图 ${slotProps.index + 1}`"
              referrerpolicy="no-referrer"
              class="h-64 w-full bg-surface-100 object-cover sm:h-72 lg:h-80 dark:bg-surface-800"
              @error="failed(slotProps.data.image_url)"
            />
          </RouterLink>
          <a
            v-else-if="safeHref(slotProps.data.link_url)"
            :href="safeHref(slotProps.data.link_url) ?? undefined"
            target="_blank"
            rel="noopener noreferrer"
            :aria-label="slotProps.data.title ?? '打开展示图链接'"
            class="block focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2"
          >
            <img
              :src="slotProps.data.image_url"
              :alt="slotProps.data.title ?? `首页展示图 ${slotProps.index + 1}`"
              referrerpolicy="no-referrer"
              class="h-64 w-full bg-surface-100 object-cover sm:h-72 lg:h-80 dark:bg-surface-800"
              @error="failed(slotProps.data.image_url)"
            />
          </a>
          <div v-else class="block">
            <img
              :src="slotProps.data.image_url"
              :alt="slotProps.data.title ?? `首页展示图 ${slotProps.index + 1}`"
              referrerpolicy="no-referrer"
              class="h-64 w-full bg-surface-100 object-cover sm:h-72 lg:h-80 dark:bg-surface-800"
              @error="failed(slotProps.data.image_url)"
            />
          </div>
          <figcaption
            v-if="slotProps.data.title"
            class="border-t border-surface-200/80 bg-surface-0/90 px-4 py-2.5 text-sm font-medium text-color break-words dark:border-surface-800 dark:bg-surface-900/90"
          >
            {{ slotProps.data.title }}
          </figcaption>
        </figure>
      </template>
    </Carousel>
    <div
      v-else
      class="overflow-hidden rounded-xl border border-surface-200 bg-surface-100 dark:border-surface-800 dark:bg-surface-800"
    >
      <img
        :src="welcomeImage"
        alt="济南大学在线测评系统"
        class="h-64 w-full object-cover sm:h-72 lg:h-80"
      />
    </div>
  </div>
</template>
