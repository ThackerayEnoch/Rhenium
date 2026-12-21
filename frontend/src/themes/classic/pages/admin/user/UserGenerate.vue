<script setup lang="ts">
import { computed, ref } from 'vue';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import Textarea from 'primevue/textarea';
import type { UserImport } from '@/features/admin/api';
import { userGenerationDraft } from '@/features/admin/userImport';

defineProps<{ blocked: boolean }>();
const emit = defineEmits<{ preview: [UserImport['items']] }>();
const usernameInput = ref('');
const nicknameInput = ref('');
const draft = computed(() => userGenerationDraft(usernameInput.value, nicknameInput.value));
const generatedAccounts = computed(() =>
  draft.value.map(({ username, nickname }, index) => ({ index, username, nickname })),
);
const columns = [
  { field: 'index', header: '序号', style: 'width: 15%' },
  { field: 'username', header: '用户名' },
  { field: 'nickname', header: '昵称' },
];
</script>

<template>
  <div class="w-full p-4 lg:p-6 bg-white">
    <!-- 标题 -->
    <h1 class="text-xl lg:text-2xl font-semibold text-gray-800 mb-4 lg:mb-6">批量账号生成器</h1>

    <!-- 输入区域 -->
    <div class="grid grid-cols-1 lg:grid-cols-2 gap-3 lg:gap-4 mb-6">
      <!-- 用户名输入 -->
      <div class="flex flex-col h-full space-y-1">
        <label class="text-sm font-medium text-gray-700 px-1">用户名</label>
        <Textarea
          v-model="usernameInput"
          rows="10"
          class="flex-grow p-2 text-sm border rounded-lg focus:ring-2 ring-blue-100 focus:border-blue-400"
          placeholder="每行一个用户名"
        />
      </div>

      <!-- 昵称输入 -->
      <div class="flex flex-col h-full space-y-1">
        <label class="text-sm font-medium text-gray-700 px-1">昵称</label>
        <Textarea
          v-model="nicknameInput"
          :rows="10"
          class="flex-grow p-2 text-sm border rounded-lg focus:ring-2 ring-blue-100 focus:border-blue-400"
          placeholder="每行对应昵称"
        />
      </div>
    </div>
    <!-- 结果展示 -->
    <!-- 结果展示部分 -->
    <div class="border-t pt-4 lg:pt-6">
      <div class="flex flex-col lg:flex-row lg:items-center justify-between mb-4">
        <h2 class="text-base lg:text-lg font-medium text-gray-800">
          生成结果 · 共 {{ generatedAccounts.length }} 个账号
        </h2>
        <div class="flex space-x-2 mt-2 lg:mt-0">
          <Button
            label="预览并导入"
            icon="pi pi-save"
            :disabled="blocked || !draft.length || draft.length > 500"
            class="p-button-sm !text-sm !px-3 !py-1.5"
            severity="success"
            @click="emit('preview', draft)"
          />
        </div>
      </div>

      <!-- 双栏布局 -->
      <div class="grid lg:grid-cols-2 gap-4">
        <!-- DataTable 表格 -->
        <div class="bg-white rounded-lg border overflow-hidden">
          <DataTable
            :value="generatedAccounts"
            :paginator="true"
            :rows="10"
            class="text-sm"
            scrollable
            scrollHeight="flex"
          >
            <Column
              v-for="col of columns"
              :key="col.field"
              :field="col.field"
              :header="col.header"
              :style="col.style"
            >
              <template #body="{ data, field }">
                <span v-if="field === 'index'" class="text-gray-500">
                  {{ data.index + 1 }}
                </span>
                <span v-else>
                  {{ typeof field === 'string' && data[field] ? data[field] : '-' }}
                </span>
              </template>
            </Column>
          </DataTable>
        </div>

        <!-- JSON预览 -->
        <div class="relative">
          <pre
            class="p-4 h-[480px] text-xs lg:text-sm bg-gray-50 rounded-lg border overflow-auto leading-relaxed"
          >
        {{ JSON.stringify(generatedAccounts, null, 2) }}
    </pre>
        </div>
      </div>
    </div>
  </div>
</template>
