<script setup lang="ts">
import { computed } from 'vue';
import { useRoute } from 'vue-router';
import Button from 'primevue/button';
import Card from 'primevue/card';
import Message from 'primevue/message';
import { settingsGroups } from '@/features/admin/systemSettings/groups';
import { useSettingsEditor } from '@/features/admin/systemSettings/editor';
import SettingsBasics from './SettingsBasics.vue';
import SettingsPolicy from './SettingsPolicy.vue';
import SettingsBanners from './SettingsBanners.vue';
import SettingsConflict from './SettingsConflict.vue';
import SettingsRepair from './SettingsRepair.vue';

const route = useRoute();
const group = computed(
  () => settingsGroups.find((section) => section.page === route.name) ?? settingsGroups[0],
);
const key = computed(() => group.value.key);
const {
  canView,
  canEdit,
  selected,
  busy,
  denied,
  readError,
  difference,
  repair,
  load,
  updateDraft,
  save,
  reread,
  upload,
} = useSettingsEditor(key);
</script>

<template>
  <div
    class="mx-auto flex w-full min-w-0 max-w-4xl flex-col gap-3 pb-8 pr-3 md:px-4"
    aria-labelledby="settings-title"
  >
    <h1 id="settings-title" class="break-words text-xl font-semibold md:text-2xl">
      {{ group.title }}
    </h1>

    <Message v-if="denied || !canView" :closable="false" severity="warn">
      {{ readError || '当前账号没有读取系统设置的权限。' }}
    </Message>
    <template v-else>
      <p v-if="busy && !selected" role="status" class="text-muted-color">正在读取设置…</p>
      <div v-if="readError" class="flex min-w-0 flex-wrap items-center gap-2">
        <Message :closable="false" severity="error">{{ readError }}</Message>
        <Button
          type="button"
          severity="secondary"
          label="重试读取"
          :disabled="busy"
          @click="load"
        />
      </div>
      <Card v-if="selected" class="min-w-0">
        <template #content>
          <div class="mb-4 flex min-w-0 flex-wrap gap-x-4 gap-y-1 text-sm text-muted-color">
            <span class="break-all">版本 {{ selected.row.revision }}</span>
            <span>{{ selected.row.is_public ? '公开配置' : '仅后台可见' }}</span>
            <span v-if="!canEdit">只读</span>
          </div>
          <p
            v-if="!selected.row.is_public && (key === 'site.basic' || key === 'home.banners')"
            class="mb-3 text-sm text-muted-color"
          >
            此配置未公开，保存后仍仅后台可见。
          </p>
          <form class="grid min-w-0 gap-4" @submit.prevent="save()">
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
                @change="updateDraft"
              />
              <SettingsBanners
                v-else-if="'items' in selected.draft"
                :value="selected.draft"
                :editable="canEdit"
                @change="updateDraft"
                @upload="upload"
              />
              <SettingsPolicy v-else :value="selected.draft" @change="updateDraft" />
            </fieldset>
            <Message v-if="selected.error" :closable="false" severity="error">{{
              selected.error
            }}</Message>
            <p
              v-if="selected.feedback"
              role="status"
              class="text-sm font-medium"
              aria-live="polite"
            >
              {{ selected.feedback }}
            </p>
            <SettingsConflict
              v-if="selected.conflict"
              :latest-revision="selected.latest?.revision"
              :differences="difference"
              :busy="busy || !canEdit"
              :can-confirm="!repair && !selected.rereadFailed"
              @reread="reread"
              @confirm="save('conflict')"
            />
            <SettingsRepair
              v-if="repair"
              :raw="repair.raw"
              :revision="repair.revision"
              :value="repair.value"
              :issues="repair.issues"
              :can-edit="canEdit"
              :disabled="busy || repair.blocked"
              :error="repair.invalid"
              @confirm="save('repair', repair.revision)"
            />
            <div v-else-if="canEdit && !selected.conflict">
              <Button type="submit" label="保存设置" :disabled="busy" :loading="busy" />
            </div>
          </form>
        </template>
      </Card>
      <p v-else-if="!busy && !readError" class="text-muted-color">此设置暂不可用。</p>
    </template>
  </div>
</template>
