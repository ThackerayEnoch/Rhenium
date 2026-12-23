<script setup lang="ts">
import { ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import Accordion from 'primevue/accordion';
import Button from 'primevue/button';
import { useNotify } from '@/shared/notify';
import { settingsGroups } from '@/features/admin/systemSettings/groups';
import { useSettingsEditor } from '@/features/admin/systemSettings/editor';
import SettingsAccordionPanel from './SettingsAccordionPanel.vue';

const route = useRoute();
const expandedKeys = ref<string[]>([]);
const {
  canView,
  canEdit,
  groups,
  busyGroups,
  loading,
  denied,
  readError,
  differenceFor,
  repairFor,
  load,
  updateDraft,
  save,
  reread,
  upload,
} = useSettingsEditor();
const notify = useNotify();

watch(
  () => route.name,
  (page) => {
    const group = settingsGroups.find((section) => section.page === page) ?? settingsGroups[0];
    if (!expandedKeys.value.includes(group.key))
      expandedKeys.value = [...expandedKeys.value, group.key];
  },
  { immediate: true },
);

watch(
  canView,
  (allowed) => {
    if (!allowed) notify.warn('当前账号没有读取系统设置的权限。');
  },
  { immediate: true },
);
</script>

<template>
  <div
    class="flex w-full min-w-0 flex-col gap-3 pb-8 pr-3 md:px-4"
    aria-labelledby="settings-title"
  >
    <h1 id="settings-title" class="text-xl font-semibold md:text-2xl">功能设置</h1>
    <p v-if="loading" role="status" class="text-muted-color">正在读取设置…</p>
    <p v-else-if="denied && !readError" class="text-muted-color">当前无法读取系统设置。</p>
    <p v-else-if="denied" role="status" class="text-muted-color">{{ readError }}</p>
    <template v-if="canView && !denied">
      <Button
        v-if="readError"
        class="self-start"
        severity="secondary"
        label="重试读取"
        :disabled="loading"
        @click="load"
      />
      <Accordion v-model:value="expandedKeys" multiple class="min-w-0">
        <SettingsAccordionPanel
          v-for="group in settingsGroups"
          :key="group.key"
          :group="group"
          :selected="groups[group.key]"
          :busy="busyGroups[group.key]"
          :loading="loading"
          :can-edit="canEdit"
          :difference="differenceFor(group.key)"
          :repair="repairFor(group.key)"
          @change="updateDraft(group.key, $event)"
          @save="(mode, revision) => save(group.key, mode, revision)"
          @reread="reread(group.key)"
          @upload="(file, index) => upload(group.key, file, index)"
        />
      </Accordion>
    </template>
  </div>
</template>
