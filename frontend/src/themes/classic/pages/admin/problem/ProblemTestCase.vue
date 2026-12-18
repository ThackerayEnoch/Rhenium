<template>
  <ConfirmPopup />
  <p
    v-if="
      loadError ||
      downloadError ||
      (actionError && !editDialog && !replacementDialog && !uploadDialog)
    "
    role="alert"
  >
    {{ loadError || downloadError || actionError }}
  </p>
  <p v-if="batchResult" role="status">{{ batchResult }}</p>
  <DataTable
    :value="testcases"
    v-model:selection="selectedTestcase"
    selectionMode="multiple"
    :metaKeySelection="false"
    dataKey="id"
    stripedRows
    :loading="loading"
  >
    <template #header>
      <div class="flex justify-between items-center p-4 border-b">
        <div class="flex gap-2">
          <Button
            label="创建测试点"
            @click="createTestcase"
            icon="pi pi-plus"
            class="p-button-sm p-button-primary"
          />
          <Button
            label="上传测试点"
            @click="uploadNormal"
            icon="pi pi-upload"
            class="p-button-sm p-button-secondary"
          />
          <Button
            label="上传压缩包"
            @click="uploadZip"
            icon="pi pi-file-zip"
            class="p-button-sm p-button-secondary"
          />
          <!--添加Tiptool-->
          <span class="text-red-500" v-tooltip.top="'测试点命名请以数字开头，如1.in 1.out'"
            ><i class="ml-1 fa-regular fa-circle-question"></i
          ></span>
        </div>
      </div>

      <!-- Header 第二行 -->
      <div class="flex justify-between items-center p-4">
        <div class="flex gap-2">
          <Button
            label="全选"
            @click="allTestcaseSelected"
            icon="pi pi-check-square"
            class="p-button-sm p-button-secondary"
          />
          <Button
            label="反选"
            @click="invertSelection"
            icon="pi pi-clone"
            class="p-button-sm p-button-secondary"
          />
          <Button
            label="删除"
            icon="pi pi-trash"
            class="p-button-sm p-button-danger"
            @click="deleteConfirm($event, selectedTestcase)"
            :disabled="busy || !selectedTestcase.length"
          />
          <Button
            label="刷新"
            @click="refreshAndResume"
            :disabled="busy"
            icon="pi pi-refresh"
            class="p-button-sm p-button-secondary"
          />
          <Button
            label="导出 ZIP"
            icon="pi pi-download"
            class="p-button-sm p-button-secondary"
            :disabled="!testcases.length || busy"
            :loading="downloading"
            @click="exportZip"
          />
        </div>
      </div>
    </template>
    <Column header="测试点序号">
      <template #body="slotProps">
        <span class="text-center">{{ slotProps.index + 1 }}</span>
      </template>
    </Column>
    <Column field="problem_id" header="所属题目ID"></Column>
    <Column field="input_file" header="输入文件"></Column>
    <Column field="output_file" header="输出文件"></Column>
    <Column header="分数"></Column>
    <Column header="子任务"></Column>
    <Column header="创建时间">
      <template #body="{ data }">{{ formatAuditDate(data.created_at) }}</template>
    </Column>
    <Column header="最近修改时间">
      <template #body="{ data }">{{ formatAuditDate(data.updated_at) }}</template>
    </Column>
    <Column header="操作">
      <template #body="slotProps">
        <div class="space-y-2">
          <div class="flex space-x-2">
            <button
              @click="openEdit(slotProps.data)"
              :disabled="busy"
              aria-label="编辑测试点"
              class="bg-blue-500 text-white p-2 rounded flex items-center justify-center w-14 h-9 hover:bg-blue-600"
              v-tooltip.top="'编辑测试点'"
            >
              <i class="fas fa-edit"></i>
            </button>
            <button
              class="bg-green-500 text-white p-2 rounded flex items-center justify-center w-14 h-9 hover:bg-green-600"
              v-tooltip.top="'替换文件'"
              @click="openReplacement(slotProps.data)"
              :disabled="busy"
              aria-label="替换文件"
            >
              <i class="fas fa-pencil-alt"></i>
            </button>
            <button
              class="bg-red-500 text-white p-2 rounded flex items-center justify-center w-14 h-9 hover:bg-red-600"
              v-tooltip.top="'删除测试点'"
              @click="deleteConfirm($event, [slotProps.data])"
              :disabled="busy"
              aria-label="删除测试点"
            >
              <i class="fas fa-trash"></i>
            </button>
          </div>
        </div>
      </template>
    </Column>
  </DataTable>
  <Dialog
    v-model:visible="editDialog"
    modal
    :closable="!busy"
    :close-on-escape="!busy"
    :style="{ width: '60vw' }"
  >
    <template #header>
      <h3 v-if="dialogType === 'create'" class="font-bold">新建测试点</h3>
      <h3 v-else class="font-bold">编辑测试点{{ activeRow?.id }}</h3>
    </template>

    <div class="flex flex-col gap-4">
      <p v-if="previewLoading" role="status">正在加载测试点</p>
      <p v-if="previewError || actionError" role="alert">{{ previewError || actionError }}</p>
      <!-- 输入/输出框 -->
      <div class="flex gap-4">
        <div class="flex-1">
          <label for="input-text" class="block mb-2">输入文件</label>
          <Textarea
            id="input-text"
            v-model="inputText"
            :readonly="previewData?.input_truncated || previewLoading || !!previewError"
            placeholder="输入文件"
            class="w-full h-96"
          />
          <small v-if="previewData?.input_truncated" class="block"
            >仅显示预览，完整大小 {{ previewData.input_size_bytes }} 字节。</small
          >
          <Button
            v-if="activeRow"
            label="下载输入"
            icon="pi pi-download"
            text
            :disabled="downloading"
            @click="readFile(activeRow, 'in')"
          />
        </div>
        <div class="flex-1">
          <label for="output-text" class="block mb-2">输出文件</label>
          <Textarea
            id="output-text"
            v-model="outputText"
            :readonly="previewData?.output_truncated || previewLoading || !!previewError"
            placeholder="输出文件"
            class="w-full h-96"
          />
          <small v-if="previewData?.output_truncated" class="block"
            >仅显示预览，完整大小 {{ previewData.output_size_bytes }} 字节。</small
          >
          <Button
            v-if="activeRow"
            label="下载输出"
            icon="pi pi-download"
            text
            :disabled="downloading"
            @click="readFile(activeRow, 'out')"
          />
        </div>
      </div>

      <div class="flex gap-4">
        <div class="flex-1">
          <label for="testcase-sort" class="block mb-2">排序</label>
          <InputNumber
            inputId="testcase-sort"
            v-model="sortOrder"
            placeholder="排序"
            class="w-full"
          />
        </div>
        <div class="flex-1">
          <label for="testcase-enabled" class="block mb-2">启用</label>
          <ToggleSwitch inputId="testcase-enabled" v-model="enabled" />
        </div>
      </div>

      <!-- 按钮 -->
      <div class="flex justify-end gap-4">
        <Button
          label="保存"
          class="p-button-success"
          @click="submit"
          :loading="busy"
          :disabled="!canSave"
        />
        <Button label="取消" class="p-button-danger" :disabled="busy" @click="editDialog = false" />
      </div>
    </div>
  </Dialog>
  <Dialog
    v-model:visible="uploadDialog"
    header="上传文件"
    modal
    :closable="!busy"
    :close-on-escape="!busy"
    :style="{ width: '70vw', height: '80vh' }"
  >
    <div class="p-4 space-y-4">
      <div>
        <label v-if="uploadType === 'zip'" class="block font-bold mb-2">上传压缩包</label>
        <label v-else class="block font-bold mb-2">上传.in和.out 文件</label>
        <Select
          v-if="uploadType === 'zip'"
          v-model="zipMode"
          aria-label="ZIP 导入模式"
          :options="zipOptions"
          option-label="label"
          option-value="value"
          class="mb-2"
          :disabled="busy"
        />
        <FileUpload
          name="inFile"
          :key="uploadType + uploadKey"
          :customUpload="true"
          @uploader="handleFileUpload"
          :multiple="uploadType === 'normal'"
          :disabled="busy"
          :maxFileSize="104857600"
          :accept="uploadType === 'zip' ? '.zip' : '.in,.out'"
        >
          <template #header="{ chooseCallback, uploadCallback, clearCallback, files }">
            <div class="flex flex-wrap justify-between items-center flex-1 gap-4">
              <div class="flex gap-2">
                <Button
                  @click="chooseCallback()"
                  label="选择文件"
                  rounded
                  outlined
                  :disabled="isUploading"
                  severity="secondary"
                ></Button>
                <Button
                  @click="uploadCallback()"
                  label="上传文件"
                  rounded
                  outlined
                  severity="success"
                  :disabled="!remainingCount(files) || isUploading || uploadNeedsRefresh"
                ></Button>
                <Button
                  @click="clearFiles(clearCallback)"
                  label="清空文件"
                  rounded
                  outlined
                  severity="danger"
                  :disabled="(!files.length && !uploadedFiles.length) || isUploading"
                ></Button>
              </div>
            </div>
          </template>

          <template #content="{ files, removeFileCallback, messages }">
            <div class="flex flex-col gap-8 pt-4">
              <Message
                v-for="message of messages"
                :key="message"
                :class="{ 'mb-8': !files.length && !uploadedFiles.length }"
                severity="error"
              >
                {{ message }}
              </Message>
              <p v-if="uploadMessage || actionError" role="alert">
                {{ uploadMessage || actionError }}
              </p>
              <p v-if="uploadNeedsRefresh" role="status">
                结果未确认。请关闭上传窗口，刷新并核对列表后重新选择文件。
              </p>
              <!-- 上传进度条 -->
              <ProgressBar v-if="uploadProgress > 0" :value="uploadProgress">
                <span class="whitespace-nowrap">{{ uploadProgress }}%</span>
              </ProgressBar>
              <div v-if="remainingCount(files) > 0">
                <h5 class="text-lg font-semibold mb-4">待上传文件</h5>
                <div class="flex flex-wrap gap-4">
                  <div
                    v-for="(file, index) of files"
                    :key="file.name + file.type + file.size"
                    v-show="!completedByName(file)"
                    class="p-4 rounded-lg border border-gray-200 flex flex-col items-center gap-2"
                  >
                    <span
                      class="font-semibold text-ellipsis max-w-60 whitespace-nowrap overflow-hidden"
                      >{{ file.name }}</span
                    >
                    <div class="text-sm text-gray-500">{{ formatSize(file.size) }}</div>
                    <Badge v-if="isUploading" value="上传中" severity="info" />
                    <Badge v-else value="待上传" severity="warn" />
                    <Button
                      label="移除"
                      @click="removeFileCallback(index)"
                      outlined
                      rounded
                      severity="danger"
                      :disabled="isUploading"
                    />
                  </div>
                </div>
              </div>

              <div v-if="uploadedFiles.length > 0">
                <h5 class="text-lg font-semibold mb-4">已上传文件</h5>
                <div class="flex flex-wrap gap-4">
                  <div
                    v-for="(file, index) of uploadedFiles"
                    :key="file.name + file.type + file.size"
                    class="p-4 rounded-lg border border-gray-200 flex flex-col items-center gap-2"
                  >
                    <span
                      class="font-semibold text-ellipsis max-w-60 whitespace-nowrap overflow-hidden"
                      >{{ file.name }}</span
                    >
                    <div class="text-sm text-gray-500">{{ formatSize(file.size) }}</div>
                    <Badge value="已上传" severity="success" />
                    <Button
                      label="移除"
                      @click="dismissUploadedFile(files, file, index, removeFileCallback)"
                      outlined
                      rounded
                      severity="danger"
                    />
                  </div>
                </div>
              </div>
            </div>
          </template>

          <template #empty>
            <div class="flex items-center justify-center flex-col py-8">
              <i class="pi pi-cloud-upload text-4xl text-gray-400 mb-4" />
              <p class="text-gray-600">拖放文件到这里上传</p>
            </div>
          </template>
        </FileUpload>
      </div>
    </div>
  </Dialog>
  <Dialog v-model:visible="replaceZipDialog" header="确认替换测试点" modal>
    <p>上传后将替换本题现有测试点。</p>
    <template #footer>
      <Button label="取消" text @click="replaceZipDialog = false" />
      <Button label="替换" severity="danger" @click="submitZipReplacement" />
    </template>
  </Dialog>
  <Dialog
    v-model:visible="replacementDialog"
    header="替换测试点文件"
    :modal="true"
    :closable="!busy"
    :close-on-escape="!busy"
    :style="{ minWidth: '400px' }"
    class="rounded-lg"
  >
    <div class="p-6">
      <div class="space-y-4">
        <label class="block text-gray-600 text-sm font-medium"
          >输入文件
          <input type="file" accept=".in" class="block" @change="selectReplacement('in', $event)" />
        </label>
        <label class="block text-gray-600 text-sm font-medium"
          >输出文件
          <input
            type="file"
            accept=".out"
            class="block"
            @change="selectReplacement('out', $event)"
          />
        </label>
        <p v-if="actionError" role="alert">{{ actionError }}</p>
      </div>
      <div class="flex justify-end space-x-2 mt-6">
        <Button
          label="取消"
          severity="secondary"
          :disabled="busy"
          @click="replacementDialog = false"
          class="px-4 py-2 text-gray-600 hover:bg-gray-50 rounded-lg transition-colors"
        />
        <Button
          label="确认"
          severity="primary"
          :loading="busy"
          :disabled="!replacementInput && !replacementOutput"
          @click="replaceFiles"
          class="px-4 py-2 rounded-lg transition-colors"
        />
      </div>
    </div>
  </Dialog>
</template>

<script setup lang="ts">
import { computed, ref, shallowRef, watch } from 'vue';
import { useRoute } from 'vue-router';
import Badge from 'primevue/badge';
import Button from 'primevue/button';
import vTooltip from 'primevue/tooltip';
import Column from 'primevue/column';
import ConfirmPopup from 'primevue/confirmpopup';
import DataTable from 'primevue/datatable';
import Dialog from 'primevue/dialog';
import FileUpload, { type FileUploadUploaderEvent } from 'primevue/fileupload';
import InputNumber from 'primevue/inputnumber';
import Message from 'primevue/message';
import ProgressBar from 'primevue/progressbar';
import Select from 'primevue/select';
import Textarea from 'primevue/textarea';
import ToggleSwitch from 'primevue/toggleswitch';
import { useConfirm } from 'primevue/useconfirm';
import { positiveId } from '@/features/submissions/progress';
import { useTestcases } from '@/features/admin/testcases';
import type { Testcase } from '@/features/admin/problemApi';
import { formatAuditDate } from '../presentation';

const route = useRoute();
const id = computed(() => positiveId(route.params.problemId));
const {
  rows: testcases,
  request,
  preview,
  action,
  download,
  selected: selectedTestcase,
  batchResult,
  uploadMessage,
  uploadProgress,
  completedFiles: uploadedFiles,
  uploadNeedsRefresh,
  edit,
  refresh,
  saveNew,
  saveUpdate,
  replace,
  remove,
  readFile,
  exportZip,
  upload,
  nextSortOrder,
} = useTestcases(id);
const { loading, error: loadError } = request;
const { loading: previewLoading, data: previewData, error: previewError } = preview;
const { busy, error: actionError } = action;
const { busy: downloading, error: downloadError } = download;
const confirm = useConfirm();
const editDialog = ref(false);
const dialogType = ref<'create' | 'edit'>('create');
const activeRow = shallowRef<Testcase>();
const inputText = ref('');
const outputText = ref('');
const sortOrder = ref<number | null>(0);
const enabled = ref(true);
const replacementDialog = ref(false);
const replacementInput = shallowRef<File | null>(null);
const replacementOutput = shallowRef<File | null>(null);
const uploadDialog = ref(false);
const isUploading = computed(() => busy.value && uploadDialog.value);
const uploadType = ref<'normal' | 'zip'>('normal');
const zipMode = ref<'append' | 'replace'>('append');
const zipOptions = [
  { label: '追加', value: 'append' },
  { label: '替换', value: 'replace' },
];
const uploadKey = ref(0);
const canSave = computed(
  () =>
    sortOrder.value !== null &&
    Number.isInteger(sortOrder.value) &&
    !busy.value &&
    !previewLoading.value &&
    (dialogType.value === 'create' || !!previewData.value),
);

function resetEditor(row?: Testcase) {
  actionError.value = '';
  activeRow.value = row;
  inputText.value = '';
  outputText.value = '';
  sortOrder.value = row?.sort_order ?? nextSortOrder();
  enabled.value = row?.is_enabled ?? true;
}

function createTestcase() {
  if (busy.value) return;
  preview.clear();
  resetEditor();
  dialogType.value = 'create';
  editDialog.value = true;
}

async function openEdit(row: Testcase) {
  resetEditor(row);
  dialogType.value = 'edit';
  editDialog.value = true;
  await edit(row);
  if (activeRow.value?.id !== row.id || previewData.value?.id !== row.id) return;
  inputText.value = previewData.value.input_content;
  outputText.value = previewData.value.output_content;
}

async function submit() {
  const order = sortOrder.value;
  if (!canSave.value || order === null) return;
  const saved =
    dialogType.value === 'create'
      ? await saveNew(inputText.value, outputText.value, order, enabled.value)
      : await saveUpdate({
          input_content: inputText.value,
          output_content: outputText.value,
          sort_order: order,
          is_enabled: enabled.value,
        });
  if (saved) editDialog.value = false;
}

function allTestcaseSelected() {
  if (!busy.value) selectedTestcase.value = [...testcases.value];
}

function invertSelection() {
  if (busy.value) return;
  const selected = new Set(selectedTestcase.value.map((row) => row.id));
  selectedTestcase.value = testcases.value.filter((item) => !selected.has(item.id));
}

function deleteConfirm(event: Event, rows: Testcase[]) {
  if (!rows.length || busy.value || !(event.currentTarget instanceof HTMLElement)) return;
  const snapshot = [...rows];
  confirm.require({
    target: event.currentTarget,
    message: `确定删除 ${snapshot.length} 个测试点？`,
    icon: 'pi pi-exclamation-triangle',
    rejectProps: { label: '取消', severity: 'secondary', outlined: true },
    acceptProps: { label: '删除', severity: 'danger' },
    accept: () => void remove(snapshot),
  });
}

function openReplacement(row: Testcase) {
  resetEditor(row);
  replacementInput.value = null;
  replacementOutput.value = null;
  replacementDialog.value = true;
}

function selectReplacement(side: 'in' | 'out', event: Event) {
  const input = event.target;
  if (!(input instanceof HTMLInputElement)) return;
  const file = input.files?.[0] ?? null;
  if (side === 'in') replacementInput.value = file;
  else replacementOutput.value = file;
}

async function replaceFiles() {
  if (
    activeRow.value &&
    (await replace(activeRow.value, replacementInput.value, replacementOutput.value))
  ) {
    replacementDialog.value = false;
  }
}

async function refreshAndResume() {
  await refresh();
  if (!loadError.value) uploadNeedsRefresh.value = false;
}

function openUpload(type: 'normal' | 'zip') {
  if (busy.value) return;
  uploadType.value = type;
  zipMode.value = 'append';
  uploadMessage.value = '';
  actionError.value = '';
  uploadProgress.value = 0;
  uploadedFiles.value = [];
  uploadKey.value += 1;
  uploadDialog.value = true;
}

function uploadNormal() {
  openUpload('normal');
}

function uploadZip() {
  openUpload('zip');
}

function completedByName(file: File) {
  return uploadedFiles.value.some((item) => item.name === file.name);
}

function remainingCount(files: File[]) {
  return files.filter((file) => !completedByName(file)).length;
}

function clearFiles(clear: () => void) {
  clear();
  uploadedFiles.value = [];
  uploadMessage.value = '';
  actionError.value = '';
  uploadProgress.value = 0;
}

function dismissUploadedFile(
  files: File[],
  file: File,
  index: number,
  remove: (index: number) => void,
) {
  const pendingIndex = files.findIndex((item) => item.name === file.name);
  if (pendingIndex >= 0) remove(pendingIndex);
  uploadedFiles.value = uploadedFiles.value.filter((_, itemIndex) => index !== itemIndex);
}

function handleFileUpload(event: FileUploadUploaderEvent) {
  const files = (Array.isArray(event.files) ? event.files : [event.files]).filter(
    (file) => !completedByName(file),
  );
  if (uploadType.value === 'normal') {
    void upload(files, 'normal');
  } else if (zipMode.value === 'append') {
    void upload(files, 'append');
  } else {
    // The ZIP dialog stays above the table. The confirmation is modal.
    confirmReplaceZip(files);
  }
}

const replaceZipDialog = ref(false);
const replaceZipFiles = shallowRef<File[]>([]);

function confirmReplaceZip(files: File[]) {
  replaceZipFiles.value = files;
  replaceZipDialog.value = true;
}

function submitZipReplacement() {
  replaceZipDialog.value = false;
  void upload(replaceZipFiles.value, 'replace');
}

function formatSize(bytes: number) {
  if (bytes === 0) return '0 B';
  const sizes = ['B', 'KB', 'MB', 'GB', 'TB'];
  const index = Math.min(sizes.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  return `${Number((bytes / 1024 ** index).toFixed(2))} ${sizes[index]}`;
}

watch(id, () => {
  editDialog.value = false;
  uploadDialog.value = false;
  replacementDialog.value = false;
  replaceZipDialog.value = false;
});
</script>
<style scoped>
/* 更改选中行的背景颜色 */
/* 选中行颜色 */
::v-deep(.p-datatable-tbody > tr.p-datatable-row-selected) {
  background-color: black !important;
  /* 选中变淡蓝色 */
  color: white !important;
  border-color: black !important;
  /* 文字颜色 */
}

::v-deep(.p-fileupload-content .p-progressbar) {
  height: 6px !important;
}
</style>
