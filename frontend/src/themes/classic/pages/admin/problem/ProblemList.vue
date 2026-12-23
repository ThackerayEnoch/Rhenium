<template>
  <div class="bg-white dark:bg-gray-800 mt-1 ml-2 mr-2 p-4 rounded-none shadow-md">
    <div id="functionArea">
      <!-- 题目列表标题 -->
      <div class="p-4 flex flex-wrap items-center gap-x-4 gap-y-2">
        <h2 class="text-2xl font-bold text-blue-500">题目列表</h2>
        <div class="flex items-center gap-2">
          <ToggleSwitch inputId="own-problems-switch" @change="modeChange" v-model="displayMode" />
          <label
            for="own-problems-switch"
            class="cursor-pointer select-none text-sm text-surface-700 dark:text-surface-200"
          >
            只显示自己创建的题目
          </label>
        </div>
      </div>
      <!-- 操作栏 -->
      <div class="flex flex-wrap items-center gap-3 p-4">
        <!-- 按钮：创建 -->
        <router-link
          v-if="canCreate"
          :to="{ name: 'NewProblem' }"
          class="bg-blue-500 hover:bg-blue-600 text-white py-2 px-4 rounded shadow-md"
        >
          + 创建
        </router-link>
        <!-- 搜索框 -->
        <span class="relative max-w-full">
          <InputText
            placeholder="输入关键词"
            aria-label="题目关键词"
            v-model:model-value="searchContent"
            class="p-2 pr-8 w-64 max-w-full rounded-md border border-gray-300"
            @keyup.enter="modeChange"
          />
          <button
            type="button"
            aria-label="搜索题目"
            class="absolute inset-y-0 right-0 flex items-center px-2 text-muted-color hover:text-primary focus-visible:outline-2"
            @click="modeChange"
          >
            <i class="pi pi-search" aria-hidden="true" />
          </button>
        </span>
        <!-- 下拉框：全部题目 -->
        <Select
          class="w-48"
          v-model="selectedStatus"
          :options="showOptions"
          optionLabel="label"
          optionValue="value"
          aria-label="可见性筛选"
          @change="modeChange"
        />
        <Select
          class="w-48"
          v-model="tagId"
          :options="tagOptions"
          optionLabel="name"
          optionValue="id"
          showClear
          placeholder="题目标签"
          aria-label="题目标签"
          @change="modeChange"
        />
        <Select
          class="w-48"
          v-model="judgeMode"
          :options="judgeOptions"
          optionLabel="label"
          optionValue="value"
          showClear
          placeholder="判题模式"
          aria-label="判题模式"
          @change="modeChange"
        />
      </div>
    </div>
    <div class="border-b border-gray-300 dark:border-gray-700 p-0 m-0 md-4" />
    <div id="tableArea">
      <ConfirmDialog />
      <Button v-if="loadError || tagsError" label="重试" @click="retry" />
      <DataTable
        :value="problems"
        stripedRows
        size="large"
        :paginator="true"
        :rows="size"
        lazy
        :first="(page - 1) * size"
        :loading="loading"
        :totalRecords="totalRecords"
        @page="loadPage($event.page + 1)"
        tableClass="text-sm p-4"
        :pt="{ tableContainer: { tabindex: 0, role: 'region', 'aria-label': '题目列表表格' } }"
      >
        <Column field="id" header="ID"></Column>
        <Column field="display_id" header="展示ID"></Column>
        <Column field="title" header="标题">
          <template #body="slotProps">
            <router-link
              :to="{ name: 'Problem', params: { problemId: slotProps.data.id } }"
              class="text-blue-400 hover:text-blue-600 hover:underline focus-visible:outline-2 focus-visible:outline-offset-2 dark:text-blue-400 dark:hover:text-blue-300"
              >{{ slotProps.data.title }}</router-link
            >
          </template>
        </Column>
        <Column field="created_by_nickname" header="创建者">
          <template #body="{ data }">{{ data.created_by_nickname?.trim() || '—' }}</template>
        </Column>
        <Column field="created_at" header="创建时间">
          <template #body="{ data }">{{ auditTime(data.created_at) }}</template>
        </Column>
        <Column field="updated_by_nickname" header="最近修改者">
          <template #body="{ data }">{{ data.updated_by_nickname?.trim() || '—' }}</template>
        </Column>
        <Column field="updated_at" header="修改时间">
          <template #body="{ data }">{{ auditTime(data.updated_at) }}</template>
        </Column>
        <Column field="status" header="状态">
          <template #body="slotProps">
            <Select
              v-if="canEdit"
              :key="visibilityVersion"
              :model-value="slotProps.data.visibility"
              :options="statusOptions"
              optionLabel="label"
              optionValue="value"
              :disabled="changing"
              aria-label="修改题目可见性"
              @change="confirmVisibility(slotProps.data, $event.value)"
            />
            <span v-else>{{
              statusOptions.find((item) => item.value === slotProps.data.visibility)?.label
            }}</span>
          </template>
        </Column>
        <Column header="操作">
          <template #body="{ data }">
            <div class="space-y-2">
              <div class="flex space-x-2">
                <router-link
                  v-if="canEdit"
                  :to="{ name: 'EditProblem', params: { problemId: data.id } }"
                  aria-label="编辑题目"
                  class="bg-blue-500 text-white p-2 rounded flex items-center justify-center w-14 h-9 hover:bg-blue-600"
                  v-tooltip.top="'编辑题目'"
                >
                  <i class="fas fa-edit"></i>
                </router-link>
                <router-link
                  v-if="canTest"
                  :to="{ name: 'Testcases', params: { problemId: data.id } }"
                  aria-label="编辑测试点"
                  class="bg-green-500 text-white p-2 rounded flex items-center justify-center w-14 h-9 hover:bg-green-600"
                  v-tooltip.top="'编辑测试点'"
                >
                  <i class="fas fa-edit"></i>
                </router-link>
              </div>
            </div>
          </template>
        </Column>
      </DataTable>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue';
import Button from 'primevue/button';
import vTooltip from 'primevue/tooltip';
import Column from 'primevue/column';
import ConfirmDialog from 'primevue/confirmdialog';
import DataTable from 'primevue/datatable';
import InputText from 'primevue/inputtext';
import Select from 'primevue/select';
import ToggleSwitch from 'primevue/toggleswitch';
import { useConfirm } from 'primevue/useconfirm';
import { useAdminProblemList } from '@/features/admin/problems';
import type { AdminProblemRow } from '@/features/admin/problemApi';
import { formatAuditDate } from '../presentation';

const {
  request,
  tags,
  change,
  page,
  size,
  keyword: searchContent,
  own: displayMode,
  visibility: selectedStatus,
  tagId,
  judgeMode,
  canEdit,
  canCreate,
  canTest,
  loadPage,
  changeVisibility,
} = useAdminProblemList();
const { data, loading, error: loadError } = request;
const { busy: changing } = change;
const { data: tagOptions, error: tagsError } = tags;
const problems = computed(() => data.value?.items ?? []);
const totalRecords = computed(() => data.value?.total ?? 0);
const statusOptions = [
  { label: '公开题目', value: 1 },
  { label: '隐藏题目', value: 2 },
];
const showOptions = [{ label: '全部题目', value: undefined }, ...statusOptions];
const judgeOptions = [
  { label: '普通判题', value: 'default' },
  { label: '特殊判题', value: 'spj' },
  { label: '交互判题', value: 'interactive' },
];
const visibilityVersion = ref(0);
const confirm = useConfirm();

function modeChange() {
  loadPage(1);
}

function retry() {
  void request.load();
  void tags.load();
}

function auditTime(value?: string | null) {
  return value && Number.isFinite(Date.parse(value)) ? formatAuditDate(value) : '—';
}

function confirmVisibility(row: AdminProblemRow, value: number) {
  visibilityVersion.value += 1;
  if (value === row.visibility) return;
  const status = statusOptions.find((item) => item.value === value);
  if (!status) return;
  confirm.require({
    message: `将「${row.title}」设为${status.label}？`,
    header: '确认修改可见性',
    acceptLabel: '确认',
    rejectLabel: '取消',
    accept: () => void changeVisibility(row, value),
  });
}
</script>

<style lang="css" scoped></style>
