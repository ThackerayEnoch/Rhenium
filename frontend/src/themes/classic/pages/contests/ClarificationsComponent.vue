<script setup lang="ts">
import type { Contest } from '@/features/contests/api';
import ClarificationWorkspace from './ClarificationWorkspace.vue';

const { contest } = defineProps<{ contest: Contest }>();
</script>

<template>
  <ClarificationWorkspace :contest="contest" mode="route" />
</template>
