<script setup lang="ts">
import { ref, shallowRef } from 'vue';
import Badge from 'primevue/badge';
import Button from 'primevue/button';
import Dialog from 'primevue/dialog';
import FileUpload, { type FileUploadUploaderEvent } from 'primevue/fileupload';
import ProgressBar from 'primevue/progressbar';
import Select from 'primevue/select';
import type { useTestcases } from '@/features/admin/testcases';
import { useNotify } from '@/shared/notify';

const { uploadType, manager } = defineProps<{
  uploadType: 'normal' | 'zip';
  manager: ReturnType<typeof useTestcases>;
}>();
const emit = defineEmits<{ close: [] }>();
const {
  action,
  request,
  completedFiles: uploadedFiles,
  uploadProgress,
  uploadNeedsRefresh,
  upload,
  refresh,
} = manager;
const { busy } = action;
const { loading } = request;
const notify = useNotify();
const zipMode = ref<'append' | 'replace'>('append');
const zipOptions = [
  { label: '追加', value: 'append' },
  { label: '替换', value: 'replace' },
];

uploadedFiles.value = [];
uploadProgress.value = 0;

async function refreshAndResume() {
  if (await refresh()) uploadNeedsRefresh.value = false;
}

const fileUpload = ref<InstanceType<typeof FileUpload>>();
function notifyUploadValidation() {
  const messages: unknown = fileUpload.value?.$data.messages;
  if (
    Array.isArray(messages) &&
    messages.every((message) => typeof message === 'string') &&
    messages.length
  ) {
    notify.error(messages.join('。'));
  }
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
</script>

<template>
  <Dialog
    :visible="true"
    @update:visible="emit('close')"
    header="上传文件"
    modal
    :closable="!busy"
    :close-on-escape="!busy"
    :style="{ width: 'min(65rem, calc(100vw - 2rem))' }"
  >
    <div class="space-y-4">
      <div>
        <Button
          v-if="uploadNeedsRefresh"
          label="刷新测试点列表"
          severity="secondary"
          :disabled="busy || loading"
          @click="refreshAndResume"
        />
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
          ref="fileUpload"
          @select="notifyUploadValidation"
          name="inFile"
          :customUpload="true"
          @uploader="handleFileUpload"
          :multiple="uploadType === 'normal'"
          :disabled="busy"
          :maxFileSize="104857600"
          :accept="uploadType === 'zip' ? '.zip' : '.in,.out'"
        >
          <template #header="{ chooseCallback, uploadCallback, clearCallback, files }">
            <div class="flex flex-wrap justify-between items-center flex-1 gap-4">
              <div class="flex flex-wrap gap-2">
                <Button
                  @click="chooseCallback()"
                  label="选择文件"
                  rounded
                  outlined
                  :disabled="busy"
                  severity="secondary"
                ></Button>
                <Button
                  @click="uploadCallback()"
                  label="上传文件"
                  rounded
                  outlined
                  severity="success"
                  :disabled="!remainingCount(files) || busy || uploadNeedsRefresh"
                ></Button>
                <Button
                  @click="clearFiles(clearCallback)"
                  label="清空文件"
                  rounded
                  outlined
                  severity="danger"
                  :disabled="(!files.length && !uploadedFiles.length) || busy"
                ></Button>
              </div>
            </div>
          </template>

          <template #content="{ files, removeFileCallback }">
            <div class="flex flex-col gap-8 pt-4">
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
                    class="max-w-full p-4 rounded-lg border border-gray-200 flex flex-col items-center gap-2"
                  >
                    <span class="max-w-full break-all font-semibold">{{ file.name }}</span>
                    <div class="text-sm text-gray-500">{{ formatSize(file.size) }}</div>
                    <Badge v-if="busy" value="上传中" severity="info" />
                    <Badge v-else value="待上传" severity="warn" />
                    <Button
                      label="移除"
                      @click="removeFileCallback(index)"
                      outlined
                      rounded
                      severity="danger"
                      :disabled="busy"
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
                    class="max-w-full p-4 rounded-lg border border-gray-200 flex flex-col items-center gap-2"
                  >
                    <span class="max-w-full break-all font-semibold">{{ file.name }}</span>
                    <div class="text-sm text-gray-500">{{ formatSize(file.size) }}</div>
                    <Badge value="已上传" severity="success" />
                    <Button
                      label="移除"
                      @click="dismissUploadedFile(files, file, index, removeFileCallback)"
                      :disabled="busy"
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
</template>
