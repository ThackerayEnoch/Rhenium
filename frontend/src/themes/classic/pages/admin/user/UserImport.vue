<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import Badge from 'primevue/badge';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import DatePicker from 'primevue/datepicker';
import Dialog from 'primevue/dialog';
import FileUpload from 'primevue/fileupload';
import InputText from 'primevue/inputtext';
import Message from 'primevue/message';
import vTooltip from 'primevue/tooltip';
import type { UserImport } from '@/features/admin/api';
import { spreadsheetLimit, useUserImport } from '@/features/admin/userImport';
import UserGenerate from './UserGenerate.vue';

const {
  selectedFiles,
  uploadedFiles,
  users,
  parsing: isUploading,
  validation,
  visible: displayDialog,
  expireTime,
  generated,
  busy: isloading,
  error,
  batchError,
  startPreview,
  parseFiles,
  save,
  closePreview,
} = useUserImport();
const route = useRoute();
const generating = computed(() => route.query.mode === 'generate');
const fileUploadKey = ref(0);
watch(uploadedFiles, (files) => {
  if (files.length) fileUploadKey.value += 1;
});

function previewGenerated({ items, ...options }: UserImport) {
  startPreview(items, options);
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
  <UserGenerate v-if="generating" @preview="previewGenerated" />
  <div v-else class="p-4 bg-white">
    <label class="block font-bold text-xl mb-2">导入用户</label>
    <FileUpload
      :key="fileUploadKey"
      name="inFile"
      :customUpload="true"
      @select="handleFileSelect"
      @uploader="parseFiles"
      :multiple="true"
      :maxFileSize="spreadsheetLimit"
      accept=".xls,.xlsx"
    >
      <template #header="{ chooseCallback, uploadCallback }">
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
              @click="parseFiles"
              label="解析文件"
              rounded
              outlined
              severity="success"
              :disabled="!selectedFiles || selectedFiles.length === 0 || isUploading"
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
            <div class="flex items-center gap-2">
              <span class="text-gray-700">过期时间</span>
              <DatePicker v-model="expireTime" dateFormat="yy/mm/dd" />
            </div>
            <small>由服务端生成密码</small>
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
    @update:visible="!$event && closePreview()"
  >
    <template #header>
      <div class="flex justify-between items-center w-full">
        <h3 class="font-bold text-lg">用户信息</h3>
        <span class="text-gray-400 text-base">可编辑用户名或昵称。遇到重复账号时整批拒绝。</span>
      </div>
    </template>
    <div class="p-4">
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
        <Column field="password" header="密码">
          <template #body="{ data }">{{ data.password ? '••••••' : '提交后生成' }}</template>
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
    <p v-if="error || batchError" role="alert">{{ error || batchError }}</p>
    <template #footer>
      <div class="flex justify-end items-center gap-4 pt-4 border-t border-gray-100">
        <Button
          @click="closePreview"
          :disabled="isloading"
          label="取消"
          severity="secondary"
          class="px-6 py-3 text-gray-600 hover:bg-gray-50 rounded-xl transition-all duration-200 font-semibold text-base border border-gray-200 hover:border-gray-300 w-32 justify-center"
        />
        <Button
          @click="save"
          :disabled="!!batchError || isloading"
          :loading="isloading"
          label="确认导入"
          severity="primary"
          class="px-6 py-3 bg-gradient-to-r from-blue-600 to-blue-500 hover:from-blue-700 hover:to-blue-600 text-white rounded-xl shadow-lg hover:shadow-xl transition-all duration-200 font-semibold text-base w-32 justify-center transform hover:scale-[1.02] active:scale-95"
        >
        </Button>
      </div>
    </template>
  </Dialog>
  <Dialog
    :visible="!!generated"
    @update:visible="!$event && (generated = undefined)"
    modal
    header="导入结果"
    :style="{ width: '60vw' }"
  >
    <p>已创建 {{ generated?.created_count }} 名用户。生成密码仅在本次结果显示。</p>
    <DataTable :value="generated?.items ?? []" paginator :rows="10" stripedRows>
      <Column field="user.username" header="用户名" />
      <Column field="user.nickname" header="昵称" />
      <Column field="generated_password" header="生成密码" />
    </DataTable>
    <template #footer>
      <Button label="关闭" severity="secondary" @click="generated = undefined" />
    </template>
  </Dialog>
</template>
