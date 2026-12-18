<template><ContestForm :key="route.fullPath" /></template>
<script setup lang="ts">
import { useRoute } from 'vue-router';
import ContestForm from './ContestForm.vue';

const route = useRoute();
</script>
