<script setup lang="ts">
defineProps<{
  title: string;
  description: string;
}>();
</script>

<template>
  <section
    class="grid justify-items-center gap-3 rounded-lg border border-surface bg-surface-card p-12 text-center"
    aria-labelledby="empty-state-title"
  >
    <div class="m-0 text-5xl font-bold leading-none text-primary" aria-hidden="true">—</div>
    <h2 id="empty-state-title" class="m-0 text-xl font-semibold text-surface-900">{{ title }}</h2>
    <p class="m-0 text-surface-500">{{ description }}</p>
  </section>
</template>
