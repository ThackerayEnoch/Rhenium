<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import Badge from 'primevue/badge';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import Dialog from 'primevue/dialog';
import FileUpload from 'primevue/fileupload';
import InputText from 'primevue/inputtext';
import Message from 'primevue/message';
import vTooltip from 'primevue/tooltip';
import type { UserImport } from '@/features/admin/api';
import { bulkModeLabels, expiryLabel, type BulkMode } from '@/features/admin/bulkUserSettings';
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
  validation,
  visible: displayDialog,
  result,
  preview,
  unavailable,
  unknownOutcome,
  busy: isloading,
  error,
  batchError,
  startPreview,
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
const { user, permits } = useAdminActor();
const blocked = computed(
  () =>
    expiryInvalid.value ||
    isloading.value ||
    (mode.value === 'OWNER_DEFAULT' && unavailable.value) ||
    (mode.value === 'CUSTOM_UNIFORM' && !custom.value),
);
watch(entry, () => {
  clear();
  custom.value = '';
  firstChange.value = true;
});
watch(
  [() => user.value?.id, () => permits('user:create')],
  () => {
    custom.value = '';
  },
  { flush: 'sync' },
);
const fileUploadKey = ref(0);
watch(uploadedFiles, (files) => {
  if (files.length) fileUploadKey.value += 1;
});

function options() {
  return {
    mode: mode.value,
    expiry: expiry.value,
    expiryText: expiryLabel(expiry.value, Intl.DateTimeFormat().resolvedOptions().timeZone),
    firstChange: mode.value === 'OWNER_DEFAULT' || !generating.value || firstChange.value,
  };
}
function previewGenerated(items: UserImport['items']) {
  if (!blocked.value) startPreview(items, options());
}
function previewFiles() {
  if (!blocked.value) void parseFiles(options());
}
function cancelPreview() {
  closePreview();
  custom.value = '';
}
async function confirmPreview() {
  const value = custom.value;
  custom.value = '';
  await save(value);
}
function handleFileSelect(event: { files: File | File[] }) {
  const files = Array.isArray(event.files) ? event.files : [event.files];
  selectedFiles.value = [...new Set([...selectedFiles.value, ...files])];
}
function removeSelectedFile(index: number) {
  selectedFiles.value.splice(index, 1);
  fileUploadKey.value += 1;
}
function removeUploadedFile(index: number) {
  uploadedFiles.value.splice(index, 1);
}
function clearAllFiles() {
  selectedFiles.value = [];
  uploadedFiles.value = [];
  fileUploadKey.value += 1;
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
  if (event.field === 'username') event.data.username = event.newValue.trim();
  if (event.field === 'nickname') event.data.nickname = event.newValue.trim();
}
</script>

<template>
  <div class="bg-white px-4 pt-4">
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
  <UserGenerate v-if="generating" :blocked="blocked" @preview="previewGenerated" />
  <div v-else class="p-4 bg-white">
    <label class="block font-bold text-xl mb-2">导入用户</label>
    <FileUpload
      :key="fileUploadKey"
      name="inFile"
      :customUpload="true"
      @select="handleFileSelect"
      @uploader="previewFiles"
      :multiple="true"
      :maxFileSize="spreadsheetLimit"
      accept=".xls,.xlsx"
    >
      <template #header="{ chooseCallback }">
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
              @click="previewFiles"
              label="解析文件"
              rounded
              outlined
              severity="success"
              :disabled="!selectedFiles.length || isUploading || blocked"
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
        </div>
      </template>

      <template #content="{ files, messages }">
        <div class="flex flex-col gap-8 pt-4">
          <Message
            v-for="message of messages"
            :key="message"
            :class="{ 'mb-8': !files.length && !uploadedFiles.length }"
            severity="error"
          >
            {{ message }}
          </Message>
          <div v-if="selectedFiles.length > 0">
            <h5 class="text-lg font-semibold mb-4">待解析文件</h5>
            <div class="flex flex-wrap gap-4">
              <div
                v-for="(file, index) of selectedFiles"
                :key="file.name + file.type + file.size"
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
                  @click="removeSelectedFile(index)"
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
                :key="file.name + file.type + file.size"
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
    <p v-if="validation" role="alert">{{ validation }}</p>
  </div>
  <Dialog
    :visible="displayDialog"
    :style="{ width: '60vw' }"
    :modal="true"
    :closable="!isloading"
    :closeOnEscape="!isloading"
    @update:visible="!$event && cancelPreview()"
  >
    <template #header>
      <div class="flex justify-between items-center w-full">
        <h3 class="font-bold text-lg">用户信息</h3>
        <span class="text-gray-400 text-base">可编辑用户名或昵称。遇到重复账号时整批拒绝。</span>
      </div>
    </template>
    <div class="p-4">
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
        :rowsPerPageOptions="[5, 10, 20]"
      >
        <Column header="序号" style="width: 15%" exportable>
          <template #body="{ index }">{{ index + 1 }}</template>
        </Column>

        <Column field="username" header="用户名">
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
            <button
              @click="users = users.filter((item) => item.id !== data.id)"
              :disabled="isloading"
              class="bg-red-500 text-white p-2 rounded flex items-center justify-center w-12 h-8 hover:bg-red-600"
              aria-label="移除预览行"
              v-tooltip.top="'移除预览行'"
            >
              <i class="fas fa-trash"></i>
            </button>
          </template>
        </Column>
      </DataTable>
    </div>
    <p v-if="unknownOutcome" role="alert">
      未能确认创建结果。请核对账号是否已创建，再开始新的导入。
    </p>
    <p v-else-if="preview?.mode === 'OWNER_DEFAULT' && unavailable" role="alert">
      固定初始密码模式不可用。请关闭预览后选择其他方式。
    </p>
    <p v-else-if="error || batchError" role="alert">{{ error || batchError }}</p>
    <template #footer>
      <div class="flex justify-end items-center gap-4 pt-4 border-t border-gray-100">
        <Button
          @click="cancelPreview"
          :disabled="isloading"
          label="取消"
          severity="secondary"
          class="px-6 py-3 text-gray-600 hover:bg-gray-50 rounded-xl transition-all duration-200 font-semibold text-base border border-gray-200 hover:border-gray-300 w-32 justify-center"
        />
        <Button
          @click="confirmPreview"
          :disabled="
            !!batchError ||
            isloading ||
            unknownOutcome ||
            (preview?.mode === 'OWNER_DEFAULT' && unavailable) ||
            (preview?.mode === 'CUSTOM_UNIFORM' && !custom)
          "
          :loading="isloading"
          label="确认导入"
          severity="primary"
          class="px-6 py-3 bg-gradient-to-r from-blue-600 to-blue-500 hover:from-blue-700 hover:to-blue-600 text-white rounded-xl shadow-lg hover:shadow-xl transition-all duration-200 font-semibold text-base w-32 justify-center transform hover:scale-[1.02] active:scale-95"
        >
        </Button>
      </div>
    </template>
  </Dialog>
  <BulkUserResult :result="result" />
</template>
