<script setup lang="ts">
import { ref } from 'vue';
import { RouterLink } from 'vue-router';
import Image from 'primevue/image';
import schoolEmblem from '../../assets/ujn.svg';
import AppMenuItem from './AppMenuItem.vue';
import { useAdminMenu } from './menu';

const { menu } = useAdminMenu();
const activeItem = ref('');
</script>

<template>
  <div class="w-full h-full bg-white dark:bg-gray-800 flex flex-col">
    <RouterLink class="p-4 mt-2 inline-block" to="/" aria-label="Rhenium 首页">
      <Image class="flex justify-center" width="70%" :src="schoolEmblem" alt="" />
    </RouterLink>
    <ul class="layout-menu m-4 mr-0 p-2 overflow-y-auto text-custom flex-1">
      <template v-for="item in menu" :key="item.label">
        <AppMenuItem v-model:active-item="activeItem" :item="item" :item-key="item.label" />
      </template>
    </ul>
  </div>
</template>

<style scoped>
.text-custom {
  font-size: 1.04rem;
}
</style>
