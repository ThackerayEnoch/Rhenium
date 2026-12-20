<template>
  <Dialog
    v-model:visible="visible"
    header="题目列表"
    :modal="true"
    :style="{ width: '60%' }"
    :breakpoints="{ '640px': '95vw' }"
  >
    <p v-if="problemSearch.rows.error.value || problemSearch.tags.error.value" role="alert">
      {{ problemSearch.rows.error.value || problemSearch.tags.error.value }}
    </p>
    <Button
      v-if="problemSearch.rows.error.value || problemSearch.tags.error.value"
      label="重试"
      @click="problemSearch.reload"
    />
    <DataTable
      v-model:selection="pageSelection"
      selectionMode="multiple"
      :metaKeySelection="false"
      dataKey="id"
      :value="problemSearch.rows.data.value?.items ?? []"
      :table-style="{ minWidth: '34rem', tableLayout: 'fixed' }"
      stripedRows
      scrollable
      class="m-0 p-0"
      lazy
      paginator
      :rows="problemSearch.pageSize"
      :first="(problemSearch.page.value - 1) * problemSearch.pageSize"
      :totalRecords="problemSearch.rows.data.value?.total ?? 0"
      :loading="problemSearch.rows.loading.value"
      @page="problemSearch.setPage($event.page + 1)"
    >
      <template #header>
        <div class="flex flex-wrap items-center gap-2">
          <span class="relative"
            ><Select
              v-model="problemSearch.tagId.value"
              :options="problemSearch.tags.data.value ?? []"
              option-label="name"
              option-value="id"
              placeholder="请选择标签"
              class="w-[50%] md:w-40"
              filter
              showClear
              aria-label="题目标签"
          /></span>
          <span class="relative"
            ><InputText
              placeholder="输入关键词"
              class="p-2 w-48 max-w-full rounded-md border border-gray-300"
              v-model="problemSearch.keyword.value"
              @keyup.enter="searchProblems" />
            <i
              class="pi pi-search absolute right-2 top-1/2 transform -translate-y-1/2 text-gray-400"
              role="button"
              tabindex="0"
              aria-label="搜索题目"
              @click="searchProblems"
              @keydown.enter.prevent="searchProblems"
              @keydown.space.prevent="searchProblems"
          /></span>
          <div class="flex items-center gap-1">
            <ToggleSwitch
              v-tooltip.top="'仅显示我创建的'"
              input-id="myProblems"
              v-model="problemSearch.own.value"
              :disabled="!problemSearch.canSearchOwn.value"
            />
            <label for="myProblems" class="text-gray-500">仅显示我创建的</label>
          </div>
        </div>
      </template>
      <Column field="id" header="题目ID" style="width: 5rem" />
      <Column field="title" header="标题">
        <template #body="{ data }"><span class="break-words">{{ data.title }}</span></template>
      </Column>
      <Column field="tags" header="标签" style="width: 7rem">
        <template #body="{ data }">
          <div class="flex flex-wrap gap-2">
            <span
              v-for="tag in data.tags"
              :key="tag.id"
              :style="{ backgroundColor: tag.color ?? undefined }"
              class="inline-flex items-center text-sm font-bold rounded px-3 py-1 text-white shadow-sm transition-colors hover:brightness-110 max-w-full truncate"
              >{{ tag.name }}</span
            >
          </div>
        </template>
      </Column>
      <Column field="submission_count" header="总提交" style="width: 5rem">
        <template #body="{ data }">{{ data.submission_count || 0 }}</template>
      </Column>
      <Column header="通过率" style="width: 5rem">
        <template #body="{ data }">{{ passRate(data) }}%</template>
      </Column>
    </DataTable>
    <Button label="保存" class="w-full" @click="confirmSelection" />
  </Dialog>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import Dialog from 'primevue/dialog';
import InputText from 'primevue/inputtext';
import Select from 'primevue/select';
import ToggleSwitch from 'primevue/toggleswitch';
import vTooltip from 'primevue/tooltip';
import type { ContestProblemChoice } from '@/features/admin/contestLineup';
import { useAdminContestProblemSearch } from '@/features/admin/contestProblemSearch';
import type { ProblemListItem } from '@/features/problems/api';

const { initialSelection } = defineProps<{ initialSelection: ContestProblemChoice[] }>();
const emit = defineEmits<{ confirm: [selection: ContestProblemChoice[]] }>();
const visible = defineModel<boolean>('visible', { required: true });
const problemSearch = useAdminContestProblemSearch();
const selected = ref(new Map<number, ContestProblemChoice>());
const pageRows = computed(() => problemSearch.rows.data.value?.items ?? []);
const pageSelection = computed({
  get: () => pageRows.value.filter(({ id }) => selected.value.has(id)),
  set(rows: ProblemListItem[]) {
    const keptIds = new Set(rows.map(({ id }) => id));
    for (const { id } of pageRows.value) {
      if (!keptIds.has(id)) selected.value.delete(id);
    }
    for (const { id, title } of rows) selected.value.set(id, { id, title });
  },
});

watch(visible, (open) => {
  if (!open) return;
  selected.value = new Map(initialSelection.map((problem) => [problem.id, problem]));
  problemSearch.reload();
});

function searchProblems() {
  void problemSearch.search();
}

function passRate(problem: ProblemListItem) {
  if (!problem.submission_count) return '0.00';
  return ((problem.ac_count * 100) / problem.submission_count).toFixed(2);
}

function confirmSelection() {
  emit('confirm', [...selected.value.values()]);
  visible.value = false;
}
</script>
