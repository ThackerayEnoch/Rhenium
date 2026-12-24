<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import Badge from 'primevue/badge';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import Dialog from 'primevue/dialog';
import FileUpload from 'primevue/fileupload';
import InputText from 'primevue/inputtext';
import type { UserImport } from '@/features/admin/api';
import { bulkModeLabels, expiryLabel, type BulkMode } from '@/features/admin/bulkUserSettings';
import { useNotify } from '@/shared/notify';
import { spreadsheetLimit, useUserImport } from '@/features/admin/userImport';
import { useAdminActor } from '@/features/admin/requests';
import BulkUserSettings from './BulkUserSettings.vue';
import BulkUserResult from './BulkUserResult.vue';
import UserGenerate from './UserGenerate.vue';

const {
  selectedFiles,
  uploadedFiles,
  users,
  parsing: isUploading,
  visible: displayDialog,
  result,
  preview,
  unavailable,
  unknownOutcome,
  busy: isloading,
  batchError,
  manualReady,
  previewGenerator,
  removePreviewRow,
  parseFiles,
  save,
  closePreview,
  clear,
} = useUserImport();
const route = useRoute();
const generating = computed(() => route.query.mode === 'generate');
const entry = computed(() => (generating.value ? 'generate' : 'import'));
const mode = ref<BulkMode>('RANDOM_ALPHANUMERIC_10');
const custom = ref('');
const firstChange = ref(true);
const expiry = ref<Date | null>(null);
const expiryInvalid = ref(false);
const selectingFiles = ref(false);
const { user, permits } = useAdminActor();
const blocked = computed(
  () =>
    !permits('user:create') ||
    expiryInvalid.value ||
    isloading.value ||
    (mode.value === 'OWNER_DEFAULT' && unavailable.value) ||
    (mode.value === 'CUSTOM_UNIFORM' && (generating.value || !custom.value)),
);
watch(
  entry,
  () => {
    clear();
    mode.value = 'RANDOM_ALPHANUMERIC_10';
    custom.value = '';
    firstChange.value = true;
  },
  { flush: 'sync' },
);
watch(
  [user, () => permits('user:create')],
  () => {
    custom.value = '';
  },
  { flush: 'sync' },
);
watch(
  mode,
  (value) => {
    clear();
    custom.value = '';
    if (value === 'OWNER_DEFAULT') firstChange.value = true;
  },
  { flush: 'sync' },
);
function options() {
  return {
    mode: mode.value,
    expiry: expiry.value,
    expiryText: expiryLabel(expiry.value, Intl.DateTimeFormat().resolvedOptions().timeZone),
    firstChange: mode.value === 'OWNER_DEFAULT' || !generating.value || firstChange.value,
  };
}
function previewGenerated(columns: { names: string; nicknames: string; passwords: string }) {
  return !blocked.value && previewGenerator(columns, options());
}
function previewFiles() {
  if (!selectingFiles.value && !blocked.value) void parseFiles(options());
}
function cancelPreview() {
  closePreview();
  custom.value = '';
}
async function confirmPreview() {
  if (expiryInvalid.value || (generating.value && preview.value?.mode === 'CUSTOM_UNIFORM')) return;
  const value = custom.value;
  custom.value = '';
  await save(value);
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
}
function formatSize(size: number) {
  return size < 1024 ? `${size} B` : `${(size / 1024).toFixed(2)} KB`;
}
function onCellEditComplete(event: {
  data: UserImport['items'][number];
  field: string;
  newValue: unknown;
}) {
  if (isloading.value || typeof event.newValue !== 'string') return;
  if (event.field === 'username' && preview.value?.mode !== 'MANUAL_PER_ROW')
    event.data.username = event.newValue.trim();
  if (event.field === 'nickname') event.data.nickname = event.newValue.trim();
}
watch(
  () => preview.value && batchError.value,
  (message) => {
    if (message) notify.error(message);
  },
);
</script>

<template>
  <UserGenerate
    v-if="generating"
    v-model:mode="mode"
    :blocked="blocked"
    :busy="isloading || displayDialog"
    :unavailable="unavailable"
    :result="result"
    :prepare="previewGenerated"
  >
    <BulkUserSettings
      :key="entry"
      :entry="entry"
      class="mb-6 mt-2"
      :unavailable="unavailable"
      :busy="isloading || isUploading || displayDialog"
      v-model:mode="mode"
      v-model:custom="custom"
      v-model:first-change="firstChange"
      v-model:expiry="expiry"
      v-model:expiry-invalid="expiryInvalid"
    />
  </UserGenerate>
  <div v-else class="min-w-0 bg-surface-0 p-4 dark:bg-surface-900">
    <h1 class="mb-2 text-xl font-bold">导入用户</h1>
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
              :disabled="isUploading"
              severity="secondary"
            ></Button>
            <Button
              @click="previewFiles"
              label="解析文件"
              rounded
              outlined
              severity="success"
              :disabled="!selectedFiles.length || selectingFiles || isUploading || blocked"
            ></Button>
            <Button
              @click="clearAllFiles"
              label="清空文件"
              rounded
              outlined
              severity="danger"
              :disabled="
                !selectedFiles ||
                !uploadedFiles ||
                (selectedFiles.length === 0 && uploadedFiles.length === 0) ||
                isUploading
              "
            ></Button>
          </div>
          <BulkUserSettings
            :key="entry"
            :entry="entry"
            :unavailable="unavailable"
            :busy="isloading || isUploading || displayDialog"
            v-model:mode="mode"
            v-model:custom="custom"
            v-model:first-change="firstChange"
            v-model:expiry="expiry"
            v-model:expiry-invalid="expiryInvalid"
          />
        </div>
      </template>

      <template #content>
        <div class="flex flex-col gap-8 pt-4">
          <div v-if="selectedFiles.length > 0">
            <h5 class="text-lg font-semibold mb-4">待解析文件</h5>
            <div class="flex flex-wrap gap-4">
              <div
                v-for="file of selectedFiles"
                :key="fileKeys.get(file)"
                class="p-4 rounded-lg border border-gray-200 flex flex-col items-center gap-2"
              >
                <span
                  class="font-semibold text-ellipsis max-w-60 whitespace-nowrap overflow-hidden"
                  >{{ file.name }}</span
                >
                <div class="text-sm text-gray-500">{{ formatSize(file.size) }}</div>
                <Badge v-if="isUploading" value="解析中" severity="info" />
                <Badge v-else value="待解析" severity="warn" />
                <Button
                  label="移除"
                  @click="removeSelectedFile(file)"
                  outlined
                  rounded
                  severity="danger"
                  :disabled="isUploading"
                />
              </div>
            </div>
          </div>

          <div v-if="uploadedFiles.length > 0">
            <h5 class="text-lg font-semibold mb-4">已解析文件</h5>
            <div class="flex flex-wrap gap-4">
              <div
                v-for="(file, index) of uploadedFiles"
                :key="fileKeys.get(file)"
                class="p-4 rounded-lg border border-gray-200 flex flex-col items-center gap-2"
              >
                <span
                  class="font-semibold text-ellipsis max-w-60 whitespace-nowrap overflow-hidden"
                  >{{ file.name }}</span
                >
                <div class="text-sm text-gray-500">{{ formatSize(file.size) }}</div>
                <Badge value="已解析" severity="success" />
                <Button
                  label="移除"
                  @click="removeUploadedFile(index)"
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
          <p class="text-gray-600">拖放文件到这里解析</p>
        </div>
      </template>
    </FileUpload>
  </div>
  <Dialog
    :visible="displayDialog"
    :style="{ width: 'min(56rem, 94vw)' }"
    :draggable="false"
    :modal="true"
    :closable="!isloading"
    :closeOnEscape="!isloading"
    @update:visible="!$event && cancelPreview()"
  >
    <template #header>
      <div class="flex min-w-0 flex-wrap items-center gap-2">
        <h3 class="font-bold text-lg">用户信息</h3>
        <span class="text-sm">
          {{ preview?.mode === 'MANUAL_PER_ROW' ? '可编辑昵称。' : '可编辑用户名或昵称。' }}
          遇到重复账号时整批拒绝。
        </span>
      </div>
    </template>
    <div class="min-w-0">
      <dl v-if="preview" class="mb-3">
        <dt>初始化方式</dt>
        <dd>{{ bulkModeLabels[preview.mode] }}</dd>
        <dt>过期时间</dt>
        <dd>{{ preview.expiryText }}</dd>
        <dt>首次改密</dt>
        <dd>{{ preview.firstChange ? '需要' : '无需' }}</dd>
      </dl>
      <DataTable
        :value="users"
        editMode="cell"
        dataKey="id"
        :loading="isloading"
        @cell-edit-complete="onCellEditComplete"
        :paginator="true"
        :rows="10"
        :pt="{ tableContainer: { class: 'overflow-auto' } }"
      >
        <Column header="序号" style="width: 15%" exportable>
          <template #body="{ index }">{{ index + 1 }}</template>
        </Column>

        <Column v-if="preview?.mode === 'MANUAL_PER_ROW'" field="username" header="用户名" />
        <Column v-else field="username" header="用户名">
          <template #editor="{ data, field }">
            <InputText v-model="data[field]" class="w-full" />
          </template>
        </Column>

        <Column field="nickname" header="昵称">
          <template #editor="{ data, field }">
            <InputText v-model="data[field]" class="w-full" />
          </template>
        </Column>
        <Column id="操作" header="操作">
          <template #body="{ data }">
            <Button
              icon="pi pi-trash"
              text
              severity="danger"
              aria-label="移除预览行"
              :disabled="isloading"
              @click="removePreviewRow(data.id)"
            />
          </template>
        </Column>
      </DataTable>
    </div>
    <template #footer>
      <div class="flex flex-wrap items-center gap-2">
        <Button @click="cancelPreview" :disabled="isloading" label="取消" severity="secondary" />
        <Button
          @click="confirmPreview"
          :disabled="
            !!batchError ||
            expiryInvalid ||
            isloading ||
            unknownOutcome ||
            (preview?.mode === 'MANUAL_PER_ROW' && !manualReady) ||
            (preview?.mode === 'OWNER_DEFAULT' && unavailable) ||
            (preview?.mode === 'CUSTOM_UNIFORM' && !custom)
          "
          :loading="isloading"
          label="确认导入"
          severity="primary"
        >
        </Button>
      </div>
    </template>
  </Dialog>
  <BulkUserResult :result="result" :inline="generating" />
</template>
