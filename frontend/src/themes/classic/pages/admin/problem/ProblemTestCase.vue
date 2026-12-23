<script setup lang="ts">
import { computed, shallowRef, watch } from 'vue';
import { useRoute } from 'vue-router';
import Button from 'primevue/button';
import Column from 'primevue/column';
import ConfirmPopup from 'primevue/confirmpopup';
import DataTable, { type DataTableRowReorderEvent } from 'primevue/datatable';
import { useConfirm } from 'primevue/useconfirm';
import { positiveId } from '@/features/submissions/progress';
import { useTestcases } from '@/features/admin/testcases';
import type { Testcase } from '@/features/admin/problemApi';
import { formatAuditDate } from '../presentation';
import TestcaseEditDialog from './TestcaseEditDialog.vue';
import TestcaseUploadDialog from './TestcaseUploadDialog.vue';
import TestcaseReplaceDialog from './TestcaseReplaceDialog.vue';

const route = useRoute();
const id = computed(() => positiveId(route.params.problemId));
const manager = useTestcases(id);
const {
  rows,
  request,
  busy,
  download,
  selected,
  uploadNeedsRefresh,
  reorderNeedsRefresh,
  orderReady,
  canReorder,
  reorder,
  moveCase,
  sortNaturally,
  remove,
  refresh,
  exportZip,
} = manager;
const { loading, error: loadError } = request;
const confirm = useConfirm();

type DialogState =
  | { kind: 'edit'; row?: Testcase }
  | { kind: 'upload'; mode: 'normal' | 'zip' }
  | { kind: 'replace'; row: Testcase };

const dialog = shallowRef<DialogState>();

async function refreshAndResume() {
  if (await refresh()) uploadNeedsRefresh.value = false;
}

function invertSelection() {
  const selection = new Set(selected.value.map((row) => row.id));
  selected.value = rows.value.filter((item) => !selection.has(item.id));
}

function deleteConfirm(event: Event, cases: Testcase[]) {
  if (!cases.length || busy.value || !(event.currentTarget instanceof HTMLElement)) return;
  const snapshot = [...cases];
  confirm.require({
    target: event.currentTarget,
    message: `确定删除 ${snapshot.length} 个测试点？`,
    icon: 'pi pi-exclamation-triangle',
    rejectProps: { label: '取消', severity: 'secondary', outlined: true },
    acceptProps: { label: '删除', severity: 'danger' },
    accept: () => void remove(snapshot),
  });
}

function onRowReorder(event: DataTableRowReorderEvent) {
  if (canReorder.value) void reorder(event.value.map((row: Testcase) => row.id));
}

watch(
  id,
  () => {
    dialog.value = undefined;
    confirm.close();
  },
  { flush: 'sync' },
);
</script>

<template>
  <div class="min-w-0 max-w-full">
    <ConfirmPopup />
    <DataTable
      class="testcase-table"
      v-model:selection="selected"
      :value="rows"
      selectionMode="multiple"
      :metaKeySelection="false"
      dataKey="id"
      stripedRows
      :loading="loading"
      :reorderableRows="canReorder"
      :pt="{ tableContainer: { tabindex: 0, role: 'region', 'aria-label': '测试点列表' } }"
      @row-reorder="onRowReorder"
    >
      <template #header>
        <div class="flex flex-wrap items-center gap-2 pb-3">
          <Button
            label="创建测试点"
            icon="pi pi-plus"
            size="small"
            :disabled="!orderReady"
            @click="dialog = { kind: 'edit' }"
          />
          <Button
            label="上传测试点"
            icon="pi pi-upload"
            size="small"
            severity="secondary"
            :disabled="!orderReady"
            @click="dialog = { kind: 'upload', mode: 'normal' }"
          />
          <Button
            label="上传压缩包"
            icon="pi pi-file-zip"
            size="small"
            severity="secondary"
            :disabled="busy"
            @click="dialog = { kind: 'upload', mode: 'zip' }"
          />
          <Button
            label="按名称自然排序"
            icon="pi pi-sort-alpha-down"
            size="small"
            severity="secondary"
            :disabled="!canReorder"
            @click="sortNaturally"
          />
        </div>
        <div class="flex flex-wrap items-center gap-2">
          <Button
            label="全选"
            icon="pi pi-check-square"
            size="small"
            severity="secondary"
            :disabled="busy"
            @click="selected = [...rows]"
          />
          <Button
            label="反选"
            icon="pi pi-clone"
            size="small"
            severity="secondary"
            :disabled="busy"
            @click="invertSelection"
          />
          <Button
            label="删除"
            icon="pi pi-trash"
            size="small"
            severity="danger"
            :disabled="busy || !selected.length"
            @click="deleteConfirm($event, selected)"
          />
          <Button
            :label="loadError || reorderNeedsRefresh ? '重试刷新' : '刷新'"
            icon="pi pi-refresh"
            size="small"
            severity="secondary"
            :disabled="busy || loading"
            @click="refreshAndResume"
          />
          <Button
            label="导出 ZIP"
            icon="pi pi-download"
            size="small"
            severity="secondary"
            :disabled="busy || !rows.length"
            :loading="download.busy.value"
            @click="exportZip"
          />
        </div>
      </template>
      <Column :rowReorder="canReorder" headerStyle="width: 2.5rem" />
      <Column header="测试点序号">
        <template #body="{ index }">{{ index + 1 }}</template>
      </Column>
      <Column field="problem_id" header="所属题目ID" />
      <Column field="input_file" header="输入文件" />
      <Column field="output_file" header="输出文件" />
      <Column header="创建时间">
        <template #body="{ data }">{{ formatAuditDate(data.created_at) }}</template>
      </Column>
      <Column header="最近修改时间">
        <template #body="{ data }">{{ formatAuditDate(data.updated_at) }}</template>
      </Column>
      <Column header="操作">
        <template #body="{ data, index }">
          <div class="flex flex-nowrap gap-1">
            <Button
              type="button"
              icon="pi pi-arrow-up"
              aria-label="上移"
              title="上移"
              text
              size="small"
              :disabled="!canReorder || index === 0"
              @click.stop="moveCase(index, -1)"
            />
            <Button
              type="button"
              icon="pi pi-arrow-down"
              aria-label="下移"
              title="下移"
              text
              size="small"
              :disabled="!canReorder || index === rows.length - 1"
              @click.stop="moveCase(index, 1)"
            />
            <Button
              type="button"
              icon="pi pi-pencil"
              aria-label="编辑测试点"
              title="编辑测试点"
              text
              size="small"
              :disabled="busy"
              @click.stop="dialog = { kind: 'edit', row: data }"
            />
            <Button
              type="button"
              icon="pi pi-file-edit"
              aria-label="替换文件"
              title="替换文件"
              text
              size="small"
              :disabled="busy"
              @click.stop="dialog = { kind: 'replace', row: data }"
            />
            <Button
              type="button"
              icon="pi pi-trash"
              aria-label="删除测试点"
              title="删除测试点"
              severity="danger"
              text
              size="small"
              :disabled="busy"
              @click.stop="deleteConfirm($event, [data])"
            />
          </div>
        </template>
      </Column>
    </DataTable>
    <TestcaseEditDialog
      v-if="dialog?.kind === 'edit'"
      :manager="manager"
      :row="dialog.row"
      @close="dialog = undefined"
    />
    <TestcaseUploadDialog
      v-else-if="dialog?.kind === 'upload'"
      :manager="manager"
      :upload-type="dialog.mode"
      @close="dialog = undefined"
    />
    <TestcaseReplaceDialog
      v-else-if="dialog?.kind === 'replace'"
      :manager="manager"
      :row="dialog.row"
      @close="dialog = undefined"
    />
  </div>
</template>

<style scoped>
.testcase-table {
  --p-datatable-row-selected-background: color-mix(
    in srgb,
    var(--p-primary-500, #3b82f6) 16%,
    var(--p-datatable-row-background)
  );
  --p-datatable-row-selected-color: var(--p-datatable-row-color);
}
</style>
