<template>
  <div>
    <ProblemEdit :key="id" :id="id" type="edit" />
  </div>
</template>
<script setup lang="ts">
import ProblemEdit from './ProblemEdit.vue';
import { computed } from 'vue';
import { useRoute } from 'vue-router';
import { positiveId } from '@/features/submissions/progress';
const route = useRoute();
const id = computed(() => positiveId(route.params.problemId));
</script>
<style scoped></style>
