<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import Badge from 'primevue/badge';
import Button from 'primevue/button';
import FileUpload from 'primevue/fileupload';
import { expiryLabel, type BulkMode } from '@/features/admin/bulkUserSettings';
import { useNotify } from '@/shared/notify';
import { maxBatchUsers, spreadsheetLimit, useUserImport } from '@/features/admin/userImport';
import { useAdminActor } from '@/features/admin/requests';
import BulkUserPreview from './BulkUserPreview.vue';
import BulkUserResult from './BulkUserResult.vue';
import BulkUserSettings from './BulkUserSettings.vue';
import UserGenerate from './UserGenerate.vue';

const {
  selectedFiles,
  uploadedFiles,
  users,
  parsing: isUploading,
  visible: hasDraft,
  result,
  preview,
  unavailable,
  unknownOutcome,
  busy: isloading,
  inputError,
  batchError,
  draftActionError,
  rowFormatErrors,
  internalDuplicates,
  dbConflicts,
  preflightChecked,
  checkingConflicts,
  manualReady,
  lastExportedRevision,
  exportStale,
  exportingDraft,
  hasDraftPasswords,
  previewPasswordsExpired,
  retryRandomPasswordsReady,
  runState,
  retryableRows,
  getRowPassword,
  previewGenerator,
  updatePolicy,
  editRowField,
  removePreviewRow,
  removeDbConflictRows,
  deduplicateInternalRows,
  regenerateRowPassword,
  regenerateAllPasswords,
  prepareRetryRandomPasswords,
  parseFiles,
  exportDraftExcel,
  runPreflight,
  save,
  retryRemaining,
  retryManualWithPasswords,
  clear,
} = useUserImport();

const route = useRoute();
const generating = computed(() => route.query.mode === 'generate');
const entry = computed(() => (generating.value ? 'generate' : 'import'));
const mode = ref<BulkMode>('RANDOM_ALPHANUMERIC_10');
const custom = ref('');
const customFieldKey = ref(0);
const firstChange = ref(true);
const expiry = ref<Date | null>(null);
const expiryInvalid = ref(false);
const selectingFiles = ref(false);
const { user, permits } = useAdminActor();

function clearCustomInput() {
  custom.value = '';
  customFieldKey.value += 1;
}

window.addEventListener('pagehide', clearCustomInput);
onScopeDispose(() => {
  clearCustomInput();
  window.removeEventListener('pagehide', clearCustomInput);
});

const blocked = computed(
  () =>
    !permits('user:create') ||
    expiryInvalid.value ||
    isloading.value ||
    (mode.value === 'OWNER_DEFAULT' && unavailable.value) ||
    (mode.value === 'CUSTOM_UNIFORM' && (generating.value || !custom.value)),
);

function currentPolicy() {
  return {
    mode: mode.value,
    expiry: expiry.value,
    expiryText: expiryLabel(expiry.value, Intl.DateTimeFormat().resolvedOptions().timeZone),
    firstChange: mode.value === 'OWNER_DEFAULT' || !generating.value || firstChange.value,
  };
}

watch(
  entry,
  () => {
    clear();
    mode.value = 'RANDOM_ALPHANUMERIC_10';
    clearCustomInput();
    firstChange.value = true;
  },
  { flush: 'sync' },
);
watch(
  [user, () => permits('user:create')],
  () => {
    clearCustomInput();
  },
  { flush: 'sync' },
);
watch(
  mode,
  (value) => {
    clear();
    clearCustomInput();
    if (value === 'OWNER_DEFAULT') firstChange.value = true;
  },
  { flush: 'sync' },
);
watch(
  [expiry, expiryInvalid, firstChange],
  () => {
    updatePolicy(currentPolicy(), expiryInvalid.value);
  },
  { flush: 'sync', immediate: true },
);

function handleApplyPaste(
  columns: { names: string; nicknames: string; passwords: string },
  opts?: { preserveExistingPasswords?: boolean; silentError?: boolean },
) {
  if (!permits('user:create') || isloading.value) return false;
  return previewGenerator(columns, currentPolicy(), opts);
}

function previewFiles() {
  if (!selectingFiles.value && !blocked.value) void parseFiles(currentPolicy());
}

async function confirmImport() {
  if (expiryInvalid.value || (generating.value && preview.value?.mode === 'CUSTOM_UNIFORM')) return;
  const value = custom.value;
  if (preview.value?.mode === 'CUSTOM_UNIFORM') clearCustomInput();
  await save(value);
}

async function handleRetryRemaining() {
  if (expiryInvalid.value || (generating.value && preview.value?.mode === 'CUSTOM_UNIFORM')) return;
  const value = custom.value;
  if (preview.value?.mode === 'CUSTOM_UNIFORM') clearCustomInput();
  await retryRemaining(value);
}

async function handleRetryManual(passwordsText: string) {
  if (expiryInvalid.value) return;
  await retryManualWithPasswords(passwordsText);
}

function handleRemoveDbConflicts() {
  const removed = removeDbConflictRows();
  if (removed > 0) notify.info(`已移除 ${removed} 行库内冲突记录。`);
}

function handleDeduplicateInternal() {
  const removed = deduplicateInternalRows();
  if (removed > 0) notify.info(`已移除 ${removed} 行批内重复记录（保留首行）。`);
}

const notify = useNotify();
const fileUpload = ref<InstanceType<typeof FileUpload>>();
const fileKeys = new WeakMap<File, number>();
let nextFileKey = 0;
let pendingSelection = Promise.resolve();
let selectionRevision = 0;
onScopeDispose(() => {
  selectionRevision += 1;
});

async function findQueuedFile(file: File) {
  const matches = selectedFiles.value.filter(
    (item) => item.name === file.name && item.size === file.size,
  );
  if (!matches.length) return;
  if (matches.includes(file)) return file;
  const bytes = new Uint8Array(await file.arrayBuffer());
  for (const item of matches) {
    const existing = new Uint8Array(await item.arrayBuffer());
    if (bytes.every((byte, index) => byte === existing[index])) return item;
  }
}

function handleFileSelect(event: { originalEvent: Event; files: File | File[] }) {
  const messages: unknown = fileUpload.value?.$data.messages;
  if (
    Array.isArray(messages) &&
    messages.every((message) => typeof message === 'string') &&
    messages.length
  ) {
    notify.error(messages.join('。'));
  }
  const accepted = Array.isArray(event.files) ? event.files : [event.files];
  const source = event.originalEvent;
  const nativeFiles =
    source.target instanceof HTMLInputElement
      ? source.target.files
      : source.type === 'drop' && source instanceof DragEvent
        ? source.dataTransfer?.files
        : undefined;
  // PrimeVue can suppress files with identical metadata in a single selection.
  // Only recover files that match a candidate that passed its type and size checks.
  const files = nativeFiles
    ? Array.from(nativeFiles).filter((file) =>
        accepted.some(
          (item) => item.name === file.name && item.type === file.type && item.size === file.size,
        ),
      )
    : accepted;
  fileUpload.value?.clear();
  if (!files.length) return;

  const revision = selectionRevision;
  selectingFiles.value = true;
  const selection = pendingSelection
    .then(async () => {
      for (const file of files) {
        if (revision !== selectionRevision) return;
        const existing = await findQueuedFile(file);
        if (revision !== selectionRevision) return;
        if (existing && selectedFiles.value.includes(existing)) continue;
        fileKeys.set(file, ++nextFileKey);
        selectedFiles.value.push(file);
      }
    })
    .catch(() => {
      if (revision === selectionRevision) notify.error('无法读取所选文件，请重新选择。');
    })
    .finally(() => {
      if (pendingSelection === selection) selectingFiles.value = false;
    });
  pendingSelection = selection;
}

function removeSelectedFile(file: File) {
  selectedFiles.value = selectedFiles.value.filter((item) => item !== file);
}

function removeUploadedFile(index: number) {
  uploadedFiles.value.splice(index, 1);
}

function clearAllFiles() {
  selectionRevision += 1;
  selectingFiles.value = false;
  selectedFiles.value = [];
  uploadedFiles.value = [];
  fileUpload.value?.clear();
  clear();
}

function formatSize(size: number) {
  return size < 1024 ? `${size} B` : `${(size / 1024).toFixed(2)} KB`;
}
</script>

<template>
  <UserGenerate
    v-if="generating"
    v-model:mode="mode"
    :blocked="blocked"
    :busy="isloading"
    :unavailable="unavailable"
    :apply-paste="handleApplyPaste"
    :clear-draft="clear"
  >
    <template #settings>
      <BulkUserSettings
        :key="entry"
        :entry="entry"
        :unavailable="unavailable"
        :busy="isloading || isUploading"
        v-model:mode="mode"
        v-model:custom="custom"
        v-model:first-change="firstChange"
        v-model:expiry="expiry"
        v-model:expiry-invalid="expiryInvalid"
      />
    </template>
    <template #preview>
      <BulkUserPreview
        entry="generate"
        :users="users"
        :policy="preview ?? currentPolicy()"
        :busy="isloading"
        :checking-conflicts="checkingConflicts"
        :exporting-draft="exportingDraft"
        :input-error="inputError"
        :batch-error="batchError"
        :draft-action-error="draftActionError"
        :row-format-errors="rowFormatErrors"
        :internal-duplicates="internalDuplicates"
        :db-conflicts="dbConflicts"
        :preflight-checked="preflightChecked"
        :export-stale="exportStale"
        :last-exported-revision="lastExportedRevision"
        :has-draft-passwords="hasDraftPasswords"
        :preview-passwords-expired="previewPasswordsExpired"
        :retry-random-passwords-ready="retryRandomPasswordsReady"
        :unavailable="unavailable"
        :unknown-outcome="unknownOutcome"
        :manual-ready="manualReady"
        :expiry-invalid="expiryInvalid"
        :custom-ready="false"
        :run-state="runState"
        :retryable-rows="retryableRows"
        :get-row-password="getRowPassword"
        @edit-field="editRowField"
        @remove-row="removePreviewRow"
        @remove-db-conflicts="handleRemoveDbConflicts"
        @deduplicate-internal="handleDeduplicateInternal"
        @regenerate-row="regenerateRowPassword"
        @regenerate-all="regenerateAllPasswords"
        @prepare-retry-random="prepareRetryRandomPasswords"
        @export-draft="exportDraftExcel"
        @preflight="runPreflight"
        @submit="confirmImport"
        @retry-remaining="handleRetryRemaining"
        @retry-manual="handleRetryManual"
        @clear-all="clear"
      />
    </template>
    <template #result>
      <BulkUserResult :result="result" :inline="true" :run-active="isloading" />
    </template>
  </UserGenerate>

  <div v-else class="w-full min-w-0 space-y-5 bg-surface-0 p-4 dark:bg-surface-900 lg:p-6">
    <div class="space-y-1">
      <h1 class="text-xl font-semibold text-surface-900 dark:text-surface-0 lg:text-2xl">
        导入用户
      </h1>
      <p class="text-sm text-muted-color">
        上传旧模板 XLS/XLSX 表格（支持多文件合并，最多 {{ maxBatchUsers }} 人、单文件 ≤ 5
        MB），确认策略后解析预览并分片导入。
      </p>
    </div>

    <section
      aria-label="导入策略设置"
      class="space-y-4 rounded-xl border border-surface-200 bg-surface-0 p-4 shadow-xs dark:border-surface-700 dark:bg-surface-900 lg:p-5"
    >
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex items-center gap-2.5">
          <span
            class="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-primary/10 text-xs font-semibold text-primary tabular-nums"
            aria-hidden="true"
            >1</span
          >
          <h2 class="text-base font-semibold text-surface-900 dark:text-surface-0">导入策略设置</h2>
        </div>
        <span class="text-xs text-muted-color">应用于本次解析并导入的全部账号</span>
      </div>

      <BulkUserSettings
        :key="entry"
        :entry="entry"
        :unavailable="unavailable"
        :busy="isloading || isUploading"
        :custom-field-key="customFieldKey"
        v-model:mode="mode"
        v-model:custom="custom"
        v-model:first-change="firstChange"
        v-model:expiry="expiry"
        v-model:expiry-invalid="expiryInvalid"
      />
    </section>

    <section
      aria-label="选择并解析 Excel 文件"
      class="space-y-4 rounded-xl border border-surface-200 bg-surface-0 p-4 shadow-xs dark:border-surface-700 dark:bg-surface-900 lg:p-5"
    >
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex items-center gap-2.5">
          <span
            class="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-primary/10 text-xs font-semibold text-primary tabular-nums"
            aria-hidden="true"
            >2</span
          >
          <h2 class="text-base font-semibold text-surface-900 dark:text-surface-0">
            选择并解析 Excel 文件
          </h2>
        </div>
        <span class="text-xs text-muted-color">支持 .xls / .xlsx · 单文件 ≤ 5 MB</span>
      </div>

      <FileUpload
        ref="fileUpload"
        name="inFile"
        :customUpload="true"
        @select="handleFileSelect"
        @uploader="previewFiles"
        :multiple="true"
        :maxFileSize="spreadsheetLimit"
        accept=".xls,.xlsx"
        :pt="{
          root: { class: '!border-0 !bg-transparent' },
          header: { class: '!border-0 !bg-transparent !px-0 !pt-0 !pb-4' },
          content: { class: '!border-0 !bg-transparent !p-0' },
        }"
      >
        <template #header="{ chooseCallback }">
          <div
            class="flex w-full min-w-0 flex-wrap items-center justify-between gap-3 rounded-lg border border-surface-200 bg-surface-50/70 px-3.5 py-2.5 dark:border-surface-700 dark:bg-surface-800/40"
          >
            <div class="flex flex-wrap items-center gap-2">
              <Button
                @click="chooseCallback()"
                label="选择文件"
                icon="pi pi-folder-open"
                outlined
                size="small"
                :disabled="isUploading || isloading"
                severity="secondary"
              />
              <Button
                @click="previewFiles"
                label="解析文件"
                icon="pi pi-file-import"
                size="small"
                severity="primary"
                :loading="isUploading"
                :disabled="!selectedFiles.length || selectingFiles || isUploading || blocked"
              />
              <Button
                @click="clearAllFiles"
                label="清空文件"
                icon="pi pi-trash"
                text
                size="small"
                severity="danger"
                :disabled="
                  (selectedFiles.length === 0 && uploadedFiles.length === 0 && !users.length) ||
                  isUploading ||
                  isloading
                "
              />
            </div>

            <div class="flex items-center gap-2 text-xs text-muted-color tabular-nums">
              <template v-if="selectedFiles.length > 0 || uploadedFiles.length > 0">
                <span>待解析 {{ selectedFiles.length }} 个</span>
                <span aria-hidden="true">·</span>
                <span>已解析 {{ uploadedFiles.length }} 个</span>
              </template>
              <span v-else>尚未选择文件</span>
            </div>
          </div>
        </template>

        <template #content>
          <div v-if="selectedFiles.length > 0 || uploadedFiles.length > 0" class="space-y-4">
            <div v-if="selectedFiles.length > 0">
              <h5 class="mb-2.5 text-sm font-semibold">待解析文件</h5>
              <div class="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
                <div
                  v-for="file of selectedFiles"
                  :key="fileKeys.get(file)"
                  class="flex min-w-0 flex-col gap-2.5 rounded-lg border border-surface-200 bg-surface-50/60 p-3.5 dark:border-surface-700 dark:bg-surface-800/40"
                >
                  <span
                    class="truncate text-sm font-semibold text-surface-900 dark:text-surface-0"
                    :title="file.name"
                    >{{ file.name }}</span
                  >
                  <div class="flex items-center justify-between gap-2">
                    <div class="flex min-w-0 items-center gap-2 text-xs text-muted-color">
                      <i
                        class="pi pi-file-excel shrink-0 text-emerald-600 dark:text-emerald-400"
                        aria-hidden="true"
                      />
                      <span class="tabular-nums">{{ formatSize(file.size) }}</span>
                      <Badge v-if="isUploading" value="解析中" severity="info" />
                      <Badge v-else value="待解析" severity="warn" />
                    </div>
                    <Button
                      label="移除"
                      icon="pi pi-times"
                      @click="removeSelectedFile(file)"
                      text
                      size="small"
                      severity="danger"
                      :disabled="isUploading || isloading"
                    />
                  </div>
                </div>
              </div>
            </div>

            <div v-if="uploadedFiles.length > 0">
              <h5 class="mb-2.5 text-sm font-semibold">已解析文件</h5>
              <div class="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
                <div
                  v-for="(file, index) of uploadedFiles"
                  :key="fileKeys.get(file)"
                  class="flex min-w-0 flex-col gap-2.5 rounded-lg border border-surface-200 bg-surface-50/60 p-3.5 dark:border-surface-700 dark:bg-surface-800/40"
                >
                  <span
                    class="truncate text-sm font-semibold text-surface-900 dark:text-surface-0"
                    :title="file.name"
                    >{{ file.name }}</span
                  >
                  <div class="flex items-center justify-between gap-2">
                    <div class="flex min-w-0 items-center gap-2 text-xs text-muted-color">
                      <i
                        class="pi pi-file-excel shrink-0 text-emerald-600 dark:text-emerald-400"
                        aria-hidden="true"
                      />
                      <span class="tabular-nums">{{ formatSize(file.size) }}</span>
                      <Badge value="已解析" severity="success" />
                    </div>
                    <Button
                      label="移除"
                      icon="pi pi-times"
                      @click="removeUploadedFile(index)"
                      text
                      size="small"
                      severity="danger"
                      :disabled="isloading"
                    />
                  </div>
                </div>
              </div>
            </div>
          </div>
        </template>

        <template #empty>
          <div
            class="flex flex-col items-center justify-center rounded-lg border-2 border-dashed border-surface-300 bg-surface-50/50 px-6 py-10 text-center dark:border-surface-700 dark:bg-surface-800/30"
          >
            <div
              class="mb-3 flex h-12 w-12 items-center justify-center rounded-full bg-primary/10 text-primary"
              aria-hidden="true"
            >
              <i class="pi pi-cloud-upload text-xl" />
            </div>
            <p class="text-sm font-medium text-surface-800 dark:text-surface-100">
              拖放 XLS / XLSX 文件到这里，或点击上方「选择文件」
            </p>
            <p class="mt-1 text-xs text-muted-color">
              从第一张表第 6 行起读取学号、姓名与分组，支持多文件合并解析
            </p>
          </div>
        </template>
      </FileUpload>
    </section>

    <BulkUserPreview
      v-if="hasDraft || Boolean(inputError)"
      entry="import"
      :users="users"
      :policy="preview ?? currentPolicy()"
      :busy="isloading"
      :checking-conflicts="checkingConflicts"
      :exporting-draft="exportingDraft"
      :input-error="inputError"
      :batch-error="batchError"
      :draft-action-error="draftActionError"
      :row-format-errors="rowFormatErrors"
      :internal-duplicates="internalDuplicates"
      :db-conflicts="dbConflicts"
      :preflight-checked="preflightChecked"
      :export-stale="exportStale"
      :last-exported-revision="lastExportedRevision"
      :has-draft-passwords="hasDraftPasswords"
      :preview-passwords-expired="previewPasswordsExpired"
      :retry-random-passwords-ready="retryRandomPasswordsReady"
      :unavailable="unavailable"
      :unknown-outcome="unknownOutcome"
      :manual-ready="manualReady"
      :expiry-invalid="expiryInvalid"
      :custom-ready="Boolean(custom)"
      :run-state="runState"
      :retryable-rows="retryableRows"
      :get-row-password="getRowPassword"
      @edit-field="editRowField"
      @remove-row="removePreviewRow"
      @remove-db-conflicts="handleRemoveDbConflicts"
      @deduplicate-internal="handleDeduplicateInternal"
      @regenerate-row="regenerateRowPassword"
      @regenerate-all="regenerateAllPasswords"
      @prepare-retry-random="prepareRetryRandomPasswords"
      @export-draft="exportDraftExcel"
      @preflight="runPreflight"
      @submit="confirmImport"
      @retry-remaining="handleRetryRemaining"
      @retry-manual="handleRetryManual"
      @clear-all="clear"
    />

    <BulkUserResult
      :result="result"
      :inline="runState.phase === 'halted'"
      :run-active="isloading"
    />
  </div>
</template>
