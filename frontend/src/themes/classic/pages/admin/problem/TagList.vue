<template>
  <div class="w-full p-4 bg-gray-50">
    <!-- 集成搜索框的标题栏 -->
    <div class="flex justify-between items-center mb-6">
      <!-- 左侧标题和搜索容器 -->
      <div class="flex items-center gap-4 flex-1">
        <h1 class="text-2xl font-bold text-gray-800">题目标签管理</h1>

        <!-- 搜索输入组 -->
        <div class="p-inputgroup flex-1" style="max-width: 360px">
          <InputText
            v-model="searchQuery"
            aria-label="标签关键词"
            placeholder="输入搜索关键词"
            class="!rounded-r-none border-r-0"
            @keyup.enter="handleSearch"
          />
          <Button
            icon="pi pi-search"
            aria-label="搜索标签"
            @click="handleSearch"
            class="bg-ujn-blue border-ujn-blue hover:bg-ujn-blue-dark text-white !rounded-l-none"
          />
        </div>
      </div>

      <!-- 右侧新增按钮 -->
      <Button
        label="新增标签"
        icon="pi pi-plus"
        @click="openNew"
        class="bg-ujn-blue hover:bg-ujn-blue-dark text-white"
      />
    </div>

    <p v-if="loadError || (!dialogVisible && actionError)" role="alert">
      {{ loadError || actionError }}
    </p>
    <Button v-if="loadError" label="重试" @click="handleSearch" />
    <p v-if="loading" role="status">正在加载标签</p>
    <!-- 标签展示区域 -->
    <div class="grid grid-cols-2 md:grid-cols-4 lg:grid-cols-6 gap-4">
      <div
        v-for="tag in tags"
        :key="tag.id"
        class="flex items-center justify-between p-3 rounded-lg shadow-sm transition-all hover:shadow-md"
        :style="{ backgroundColor: tag.color ?? undefined }"
      >
        <span class="font-bold text-white text-sm" :class="textColor(tag.color)">
          {{ tag.name }}
        </span>
        <div class="flex space-x-2">
          <i
            class="pi pi-pencil cursor-pointer hover:text-white"
            :class="textColor(tag.color)"
            role="button"
            tabindex="0"
            :aria-label="`编辑 ${tag.name}`"
            @click="editTag(tag)"
            @keydown.enter.prevent="editTag(tag)"
            @keydown.space.prevent="editTag(tag)"
          ></i>
          <i
            class="pi pi-trash cursor-pointer hover:text-red-500"
            :class="textColor(tag.color)"
            role="button"
            tabindex="0"
            :aria-label="`删除 ${tag.name}`"
            @click="confirmDelete(tag)"
            @keydown.enter.prevent="confirmDelete(tag)"
            @keydown.space.prevent="confirmDelete(tag)"
          ></i>
        </div>
      </div>
    </div>

    <!-- 新增/编辑对话框 -->
    <Dialog
      v-model:visible="dialogVisible"
      :closable="!saving"
      :close-on-escape="!saving"
      :header="formTitle"
      :style="{ width: '400px' }"
    >
      <div class="space-y-4">
        <InputText
          v-model="currentTag.name"
          aria-label="标签名称"
          placeholder="标签名称"
          class="w-full"
        />

        <!-- 颜色选择器 -->
        <div class="grid grid-cols-5 gap-2">
          <div
            v-for="color in colorPalette"
            :key="color"
            class="h-8 w-full rounded cursor-pointer border-2 transition-all"
            :class="{ 'border-white scale-110': currentTag.color === color }"
            :style="{ backgroundColor: color }"
            role="button"
            tabindex="0"
            :aria-label="color"
            :aria-pressed="currentTag.color === color"
            @click="currentTag.color = color"
            @keydown.enter.prevent="currentTag.color = color"
            @keydown.space.prevent="currentTag.color = color"
          ></div>
        </div>
        <Textarea
          v-model="currentTag.description"
          aria-label="标签描述"
          placeholder="标签描述"
          class="w-full"
        />
        <label class="flex items-center gap-2" for="tag-enabled">
          <ToggleSwitch v-model="currentTag.is_enabled" inputId="tag-enabled" />
          启用
        </label>
        <p v-if="actionError" role="alert">{{ actionError }}</p>
      </div>

      <template #footer>
        <Button label="取消" class="p-button-text" :disabled="saving" @click="closeDialog" />
        <Button
          :label="formAction"
          class="bg-ujn-blue text-white"
          :loading="saving"
          :disabled="!currentTag.name.trim()"
          @click="saveTag"
        />
      </template>
    </Dialog>

    <!-- 删除确认 -->
    <ConfirmDialog></ConfirmDialog>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue';
import Button from 'primevue/button';
import ConfirmDialog from 'primevue/confirmdialog';
import Dialog from 'primevue/dialog';
import InputText from 'primevue/inputtext';
import Textarea from 'primevue/textarea';
import ToggleSwitch from 'primevue/toggleswitch';
import { useConfirm } from 'primevue/useconfirm';
import { useTagManagement } from '@/features/admin/tags';
import type { AdminTag, TagWrite } from '@/features/admin/problemApi';
import { colorPalette } from './palette';

const {
  search: searchQuery,
  query,
  action,
  refresh: handleSearch,
  save,
  remove,
} = useTagManagement();
const { data: tags, loading, error: loadError } = query;
const { error: actionError, busy: saving } = action;
const confirm = useConfirm();
const dialogVisible = ref(false);
const id = ref<number>();
const currentTag = ref<TagWrite>({ name: '', color: colorPalette[0], is_enabled: true });
const formTitle = computed(() => (id.value === undefined ? '新增标签' : '编辑标签'));
const formAction = computed(() => (id.value === undefined ? '创建' : '保存'));

function openNew() {
  id.value = undefined;
  currentTag.value = { name: '', color: colorPalette[0], is_enabled: true };
  actionError.value = '';
  dialogVisible.value = true;
}

function editTag(tag: AdminTag) {
  id.value = tag.id;
  const { name, color, description, is_enabled } = tag;
  currentTag.value = { name, color, description, is_enabled };
  actionError.value = '';
  dialogVisible.value = true;
}

function closeDialog() {
  dialogVisible.value = false;
}

async function saveTag() {
  if (await save(id.value, currentTag.value)) closeDialog();
}

function confirmDelete(tag: AdminTag) {
  if (saving.value) return;
  confirm.require({
    header: '确认删除',
    message: `确定要删除「${tag.name}」标签吗？这会移除题目和反馈中的关联。`,
    acceptLabel: '删除',
    rejectLabel: '取消',
    accept: () => void remove(tag.id),
  });
}
const textColor = (hexColor?: string | null) => {
  if (!hexColor) return 'text-gray-800';
  const r = parseInt(hexColor.substring(1, 3), 16);
  const g = parseInt(hexColor.substring(3, 5), 16);
  const b = parseInt(hexColor.substring(5, 7), 16);
  const brightness = (r * 299 + g * 587 + b * 114) / 1000;
  return brightness > 128 ? 'text-gray-800' : 'text-white';
};
</script>

<style scoped>
/* 自定义济南大学主题蓝 */
.bg-ujn-blue {
  background-color: #2a5caa;
}

.hover\:bg-ujn-blue-dark:hover {
  background-color: #1e416f;
}
</style>
