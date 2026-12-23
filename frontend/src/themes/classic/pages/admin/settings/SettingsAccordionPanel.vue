<script setup lang="ts">
import { watch } from 'vue';
import AccordionContent from 'primevue/accordioncontent';
import AccordionHeader from 'primevue/accordionheader';
import AccordionPanel from 'primevue/accordionpanel';
import Button from 'primevue/button';
import type { useSettingsEditor } from '@/features/admin/systemSettings/editor';
import type { settingsGroups } from '@/features/admin/systemSettings/groups';
import type { SettingsValue } from '@/features/admin/systemSettings/values';
import { useNotify } from '@/shared/notify';
import SettingsBasics from './SettingsBasics.vue';
import SettingsPolicy from './SettingsPolicy.vue';
import SettingsBanners from './SettingsBanners.vue';
import SettingsConflict from './SettingsConflict.vue';
import SettingsRepair from './SettingsRepair.vue';

type Editor = ReturnType<typeof useSettingsEditor>;
const { group, canEdit, repair } = defineProps<{
  group: (typeof settingsGroups)[number];
  selected: Editor['groups'][keyof Editor['groups']];
  busy: boolean;
  loading: boolean;
  canEdit: boolean;
  difference: ReturnType<Editor['differenceFor']>;
  repair: ReturnType<Editor['repairFor']>;
}>();
const key = group.key;
const emit = defineEmits<{
  change: [value: SettingsValue];
  upload: [file: File, index: number];
  reread: [];
  save: [mode: 'normal' | 'conflict' | 'repair', revision?: string];
}>();
const notify = useNotify();
watch(
  () => repair?.invalid,
  (message) => {
    if (message && canEdit) notify.error(message);
  },
);
</script>

<template>
  <AccordionPanel :value="key" class="min-w-0">
    <AccordionHeader class="min-w-0 gap-2">
      <span class="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1">
        <span class="flex items-center gap-2">
          <i :class="group.icon" aria-hidden="true" />
          {{ group.title }}
        </span>
        <span v-if="selected" class="break-all text-xs font-normal text-muted-color">
          版本 {{ selected.row.revision }} ·
          {{ selected.row.is_public ? '公开配置' : '仅后台可见' }}
        </span>
        <span v-if="!canEdit" class="text-xs font-normal text-muted-color">只读</span>
      </span>
    </AccordionHeader>
    <AccordionContent>
      <template v-if="selected">
        <p
          v-if="!selected.row.is_public && (key === 'site.basic' || key === 'home.banners')"
          class="mb-3 text-sm text-muted-color"
        >
          此配置未公开，保存后仍仅后台可见。
        </p>
        <form class="grid min-w-0 gap-4" @submit.prevent="emit('save', 'normal')">
          <p v-if="repair && canEdit" class="text-sm font-medium">
            以下是修复草稿。请核对原始配置和修复值后再确认保存。
          </p>
          <fieldset
            v-if="!repair || canEdit"
            class="m-0 min-w-0 border-0 p-0"
            :disabled="!canEdit || busy"
          >
            <legend class="sr-only">{{ group.title }}</legend>
            <SettingsBasics
              v-if="'site_name' in selected.draft"
              :value="selected.draft"
              @change="emit('change', $event)"
            />
            <SettingsBanners
              v-else-if="'items' in selected.draft"
              :value="selected.draft"
              :editable="canEdit"
              @change="emit('change', $event)"
              :busy="busy"
              @upload="(file, index) => emit('upload', file, index)"
            />
            <SettingsPolicy v-else :value="selected.draft" @change="emit('change', $event)" />
          </fieldset>
          <SettingsConflict
            v-if="selected.conflict"
            :latest-revision="selected.latest?.revision"
            :differences="difference"
            :busy="busy || !canEdit"
            :can-confirm="!repair && !selected.rereadFailed"
            @reread="emit('reread')"
            @confirm="emit('save', 'conflict')"
          />
          <SettingsRepair
            v-if="repair"
            :raw="repair.raw"
            :revision="repair.revision"
            :value="repair.value"
            :issues="repair.issues"
            :can-edit="canEdit"
            :disabled="busy || repair.blocked"
            @confirm="emit('save', 'repair', repair.revision)"
          />
          <div v-else-if="canEdit && !selected.conflict">
            <Button type="submit" label="保存设置" :disabled="busy" :loading="busy" />
          </div>
        </form>
      </template>
      <p v-else-if="!loading" class="text-muted-color">此设置暂不可用。</p>
    </AccordionContent>
  </AccordionPanel>
</template>
