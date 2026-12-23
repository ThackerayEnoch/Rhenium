<script setup lang="ts">
import { onMounted } from 'vue';
import { useRouter } from 'vue-router';
import { useAuthSession } from '@/features/auth/injection';
import LoadingState from '@/shared/LoadingState.vue';

const auth = useAuthSession();
const router = useRouter();

onMounted(() => {
  const user = auth.state.user;
  if (auth.state.status === 'authenticated' && user) void router.replace(`/users/${user.id}`);
});
</script>

<template>
  <LoadingState />
</template>
