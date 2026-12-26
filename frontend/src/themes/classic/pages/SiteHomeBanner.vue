<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { RouterLink } from 'vue-router';
import Carousel from 'primevue/carousel';
import { resolveSiteImageUrl, safeSiteLink, type SiteBanner } from '@/features/site/presentation';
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

function resolveImageSrc(url: string): string {
  return resolveSiteImageUrl(url) ?? url;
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
  <div aria-label="首页展示图" class="home-banner min-w-0 overflow-hidden">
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
        contentContainer: { class: 'relative min-w-0 overflow-hidden' },
        content: { class: 'min-w-0' },
        viewport: { class: 'w-full overflow-hidden' },
      }"
    >
      <template #item="slotProps">
        <figure class="relative m-0 overflow-hidden bg-white dark:bg-surface-900">
          <RouterLink
            v-if="isInternalLink(slotProps.data.link_url)"
            :to="safeHref(slotProps.data.link_url)!"
            :aria-label="slotProps.data.title ?? '打开展示图链接'"
            class="home-banner-frame block focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-[-2px]"
          >
            <img
              :src="resolveImageSrc(slotProps.data.image_url)"
              :alt="slotProps.data.title ?? `首页展示图 ${slotProps.index + 1}`"
              referrerpolicy="no-referrer"
              class="relative z-[1] block h-full w-full object-contain"
              @error="failed(slotProps.data.image_url)"
            />
            <img
              :src="resolveImageSrc(slotProps.data.image_url)"
              alt=""
              aria-hidden="true"
              referrerpolicy="no-referrer"
              class="pointer-events-none absolute inset-0 z-0 h-full w-full scale-110 object-cover opacity-30 blur-2xl"
            />
          </RouterLink>
          <a
            v-else-if="safeHref(slotProps.data.link_url)"
            :href="safeHref(slotProps.data.link_url) ?? undefined"
            target="_blank"
            rel="noopener noreferrer"
            :aria-label="slotProps.data.title ?? '打开展示图链接'"
            class="home-banner-frame block focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-[-2px]"
          >
            <img
              :src="resolveImageSrc(slotProps.data.image_url)"
              :alt="slotProps.data.title ?? `首页展示图 ${slotProps.index + 1}`"
              referrerpolicy="no-referrer"
              class="relative z-[1] block h-full w-full object-contain"
              @error="failed(slotProps.data.image_url)"
            />
            <img
              :src="resolveImageSrc(slotProps.data.image_url)"
              alt=""
              aria-hidden="true"
              referrerpolicy="no-referrer"
              class="pointer-events-none absolute inset-0 z-0 h-full w-full scale-110 object-cover opacity-30 blur-2xl"
            />
          </a>
          <div v-else class="home-banner-frame block">
            <img
              :src="resolveImageSrc(slotProps.data.image_url)"
              :alt="slotProps.data.title ?? `首页展示图 ${slotProps.index + 1}`"
              referrerpolicy="no-referrer"
              class="relative z-[1] block h-full w-full object-contain"
              @error="failed(slotProps.data.image_url)"
            />
            <img
              :src="resolveImageSrc(slotProps.data.image_url)"
              alt=""
              aria-hidden="true"
              referrerpolicy="no-referrer"
              class="pointer-events-none absolute inset-0 z-0 h-full w-full scale-110 object-cover opacity-30 blur-2xl"
            />
          </div>
          <figcaption
            v-if="slotProps.data.title"
            :class="[
              'pointer-events-none absolute inset-x-0 bottom-0 z-[2] bg-gradient-to-t from-black/70 via-black/35 to-transparent px-5 pt-10 text-sm font-medium text-white drop-shadow-sm break-words',
              available.length > 1 ? 'pb-11' : 'pb-4',
            ]"
          >
            {{ slotProps.data.title }}
          </figcaption>
        </figure>
      </template>
    </Carousel>
    <div v-else class="home-banner-frame overflow-hidden bg-white dark:bg-surface-900">
      <img
        :src="welcomeImage"
        alt="济南大学在线测评系统"
        class="relative z-[1] block h-full w-full object-contain"
      />
    </div>
  </div>
</template>

<style scoped>
.home-banner-frame {
  position: relative;
  width: 100%;
  aspect-ratio: 9 / 2;
  min-height: 10rem;
  max-height: 18rem;
  overflow: hidden;
}

.home-banner :deep(.p-carousel-content-container) {
  position: relative;
  overflow: hidden;
}

.home-banner :deep(.p-carousel-indicator-list) {
  position: absolute;
  bottom: 0.75rem;
  left: 50%;
  transform: translateX(-50%);
  z-index: 10;
  margin: 0;
  padding: 0.375rem 0.625rem;
  gap: 0.5rem;
  align-items: center;
  border-radius: 9999px;
  background: rgb(0 0 0 / 0.32);
  backdrop-filter: blur(4px);
}

.home-banner :deep(.p-carousel-indicator-button) {
  width: 0.5rem;
  height: 0.5rem;
  border-radius: 9999px;
  background: rgb(255 255 255 / 0.55);
  transition:
    width 0.2s ease,
    background-color 0.2s ease,
    opacity 0.2s ease;
}

.home-banner :deep(.p-carousel-indicator-button:hover) {
  background: rgb(255 255 255 / 0.85);
}

.home-banner :deep(.p-carousel-indicator-active .p-carousel-indicator-button) {
  width: 1.375rem;
  background: rgb(255 255 255 / 0.98);
}

.home-banner :deep(.p-carousel-indicator-button:focus-visible) {
  outline: 2px solid rgb(255 255 255 / 0.95);
  outline-offset: 2px;
  box-shadow: 0 0 0 3px rgb(0 0 0 / 0.45);
}
</style>
