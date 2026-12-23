<script setup lang="ts">
import { computed } from 'vue';
import { useRoute } from 'vue-router';
import { adminMenuPage, type AdminMenuItem } from './menu';

const {
  item,
  itemKey,
  parentKey = '',
  root = true,
} = defineProps<{
  item: AdminMenuItem;
  itemKey: string;
  parentKey?: string;
  root?: boolean;
}>();
const activeItem = defineModel<string>('activeItem', { required: true });
const route = useRoute();
const isActiveMenu = computed(
  () => activeItem.value === itemKey || activeItem.value.startsWith(itemKey + '/'),
);

function toggle() {
  activeItem.value = isActiveMenu.value ? parentKey : itemKey;
}
</script>

<template>
  <li :class="{ 'layout-root-menuitem': root, 'active-menuitem': isActiveMenu }">
    <div v-if="root" class="layout-menuitem-root-text">{{ item.label }}</div>
    <a
      v-if="'items' in item"
      role="button"
      @click="toggle()"
      @keydown.enter.prevent="toggle()"
      @keydown.space.prevent="toggle()"
      :aria-expanded="isActiveMenu"
      tabindex="0"
    >
      <i :class="item.icon" class="layout-menuitem-icon" aria-hidden="true"></i>
      <span class="layout-menuitem-text">{{ item.label }}</span>
      <i class="pi pi-fw pi-angle-down layout-submenu-toggler" v-if="'items' in item"></i>
    </a>
    <router-link
      v-else
      :class="{
        'settings-menu-link': item.page === 'AdminSiteBasics',
        'active-route':
          route.name !== 'AdminNotices' &&
          adminMenuPage(route.name) === item.page &&
          route.query.mode === item.query?.mode,
      }"
      tabindex="0"
      @click="activeItem = itemKey"
      :to="{ name: item.page, query: item.query }"
    >
      <i :class="item.icon" class="layout-menuitem-icon" aria-hidden="true"></i>
      <span class="layout-menuitem-text">{{ item.label }}</span>
    </router-link>
    <Transition v-if="'items' in item" name="layout-submenu">
      <ul v-show="root ? true : isActiveMenu" class="layout-submenu">
        <app-menu-item
          v-for="child in item.items"
          :key="child.label"
          v-model:active-item="activeItem"
          :item="child"
          :item-key="itemKey + '/' + child.label"
          :parent-key="itemKey"
          :root="false"
        />
      </ul>
    </Transition>
  </li>
</template>

<style scoped>
@media (max-width: 575px) {
  .layout-menu .layout-submenu a {
    min-width: 0;
    margin-inline-start: 0;
    justify-content: center;
    min-height: 44px;
    padding-inline: 0;
  }

  .layout-submenu .layout-menuitem-icon {
    margin-inline-end: 0;
  }

  .layout-menuitem-text,
  .layout-submenu-toggler {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .layout-menu .layout-submenu .settings-menu-link {
    flex-direction: column;
    gap: 3px;
  }

  .settings-menu-link .layout-menuitem-text {
    position: static;
    width: auto;
    height: auto;
    clip-path: none;
    white-space: normal;
    text-align: center;
    text-wrap: balance;
    font-size: 0.625rem;
    line-height: 1.2;
  }

  .layout-menu .layout-menuitem-root-text {
    overflow-wrap: anywhere;
  }
}

.layout-submenu a:focus-visible {
  outline: 2px solid var(--p-primary-color);
  outline-offset: -2px;
}
</style>
