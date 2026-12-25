<script setup lang="ts">
import { computed } from 'vue';
import { RouterLink } from 'vue-router';
import { parseFooterSegments } from '@/features/site/presentation';

const { text } = defineProps<{ text: string }>();
const segments = computed(() => parseFooterSegments(text));
</script>

<template>
  <template v-for="(segment, index) in segments" :key="index">
    <template v-if="segment.kind === 'text'">{{ segment.text }}</template>
    <a
      v-else-if="segment.external"
      :href="segment.href"
      target="_blank"
      rel="noopener noreferrer"
      class="font-medium text-primary hover:underline"
    >
      {{ segment.label }}
    </a>
    <RouterLink v-else :to="segment.href" class="font-medium text-primary hover:underline">
      {{ segment.label }}
    </RouterLink>
  </template>
</template>
