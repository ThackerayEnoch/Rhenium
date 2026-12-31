<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import Badge from 'primevue/badge';
import Button from 'primevue/button';
import FileUpload from 'primevue/fileupload';
import { expiryLabel, type BulkMode } from '@/features/admin/bulkUserSettings';
import { useNotify } from '@/shared/notify';
import {
  maxBatchUsers,
  spreadsheetLimit,
  useUserImport,
  type RuleGeneratorConfig,
} from '@/features/admin/userImport';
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
  generateByRule,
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

function handleApplyRule(config: RuleGeneratorConfig) {
  return !blocked.value && generateByRule(config, currentPolicy());
}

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
    :apply-rule="handleApplyRule"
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

  <div v-else class="min-w-0 space-y-5 bg-surface-0 p-4 dark:bg-surface-900 lg:p-6">
    <div class="space-y-1">
      <h1 class="text-xl font-semibold text-surface-900 dark:text-surface-0 lg:text-2xl">
        导入用户
      </h1>
      <p class="text-sm text-muted-color">
        支持单文件或多文件合并导入（最多 {{ maxBatchUsers }} 人，每文件不超过 5
        MB），逐人随机密码模式可在导入前预览与导出草稿 Excel。
      </p>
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
    >
      <template #header="{ chooseCallback }">
        <div class="flex w-full min-w-0 flex-wrap items-center gap-3">
          <div class="flex flex-wrap gap-2">
            <Button
              @click="chooseCallback()"
              label="选择文件"
              rounded
              outlined
              size="small"
              :disabled="isUploading || isloading"
              severity="secondary"
            />
            <Button
              @click="previewFiles"
              label="解析文件"
              rounded
              outlined
              size="small"
              severity="success"
              :disabled="!selectedFiles.length || selectingFiles || isUploading || blocked"
            />
            <Button
              @click="clearAllFiles"
              label="清空文件"
              rounded
              outlined
              size="small"
              severity="danger"
              :disabled="
                (selectedFiles.length === 0 && uploadedFiles.length === 0 && !users.length) ||
                isUploading ||
                isloading
              "
            />
          </div>
          <BulkUserSettings
            :key="entry"
            :entry="entry"
            class="w-full"
            :unavailable="unavailable"
            :busy="isloading || isUploading"
            :custom-field-key="customFieldKey"
            v-model:mode="mode"
            v-model:custom="custom"
            v-model:first-change="firstChange"
            v-model:expiry="expiry"
            v-model:expiry-invalid="expiryInvalid"
          />
        </div>
      </template>

      <template #content>
        <div class="flex flex-col gap-6 pt-4">
          <div v-if="selectedFiles.length > 0">
            <h5 class="mb-3 text-base font-semibold">待解析文件</h5>
            <div class="flex flex-wrap gap-3">
              <div
                v-for="file of selectedFiles"
                :key="fileKeys.get(file)"
                class="flex flex-col items-center gap-2 rounded-lg border border-surface-200 p-3 dark:border-surface-700"
              >
                <span
                  class="max-w-60 overflow-hidden text-ellipsis whitespace-nowrap text-sm font-semibold"
                  >{{ file.name }}</span
                >
                <div class="text-xs text-muted-color">{{ formatSize(file.size) }}</div>
                <Badge v-if="isUploading" value="解析中" severity="info" />
                <Badge v-else value="待解析" severity="warn" />
                <Button
                  label="移除"
                  @click="removeSelectedFile(file)"
                  outlined
                  rounded
                  size="small"
                  severity="danger"
                  :disabled="isUploading || isloading"
                />
              </div>
            </div>
          </div>

          <div v-if="uploadedFiles.length > 0">
            <h5 class="mb-3 text-base font-semibold">已解析文件</h5>
            <div class="flex flex-wrap gap-3">
              <div
                v-for="(file, index) of uploadedFiles"
                :key="fileKeys.get(file)"
                class="flex flex-col items-center gap-2 rounded-lg border border-surface-200 p-3 dark:border-surface-700"
              >
                <span
                  class="max-w-60 overflow-hidden text-ellipsis whitespace-nowrap text-sm font-semibold"
                  >{{ file.name }}</span
                >
                <div class="text-xs text-muted-color">{{ formatSize(file.size) }}</div>
                <Badge value="已解析" severity="success" />
                <Button
                  label="移除"
                  @click="removeUploadedFile(index)"
                  outlined
                  rounded
                  size="small"
                  severity="danger"
                  :disabled="isloading"
                />
              </div>
            </div>
          </div>
        </div>
      </template>

      <template #empty>
        <div class="flex flex-col items-center justify-center py-6">
          <i class="pi pi-cloud-upload mb-3 text-4xl text-muted-color" />
          <p class="text-sm text-muted-color">拖放 XLS / XLSX 文件到这里，或点击上方「选择文件」</p>
        </div>
      </template>
    </FileUpload>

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
