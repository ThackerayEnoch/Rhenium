<script setup lang="ts">
defineProps<{
  title: string;
  description: string;
}>();
</script>

<template>
  <section class="state-panel" aria-labelledby="empty-state-title">
    <div class="state-icon" aria-hidden="true">—</div>
    <h2 id="empty-state-title">{{ title }}</h2>
    <p>{{ description }}</p>
  </section>
</template>
