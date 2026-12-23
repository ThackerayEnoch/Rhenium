<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import Button from 'primevue/button';
import Dialog from 'primevue/dialog';
import InputNumber from 'primevue/inputnumber';
import Textarea from 'primevue/textarea';
import ToggleSwitch from 'primevue/toggleswitch';
import type { Testcase } from '@/features/admin/problemApi';
import type { useTestcases } from '@/features/admin/testcases';

const { manager, row } = defineProps<{
  manager: ReturnType<typeof useTestcases>;
  row?: Testcase;
}>();
const emit = defineEmits<{ close: [] }>();
const {
  action,
  download,
  preview,
  edit,
  saveNew,
  saveUpdate,
  readFile,
  orderReady,
  nextSortOrder,
} = manager;
const { busy } = action;
const { busy: downloading } = download;
const { data: previewData, loading: previewLoading, error: previewError } = preview;
const inputText = ref('');
const outputText = ref('');
const enteredSortOrder = ref<number | null>();
const sortOrder = computed({
  get: () =>
    enteredSortOrder.value === undefined
      ? (row?.sort_order ?? (orderReady.value ? nextSortOrder() : null))
      : enteredSortOrder.value,
  set: (value) => {
    enteredSortOrder.value = value;
  },
});
const enabled = ref(row?.is_enabled ?? true);

preview.clear();
if (row) void edit(row);
watch(previewData, (data) => {
  if (!data || data.id !== row?.id) return;
  inputText.value = data.input_content;
  outputText.value = data.output_content;
});

const canSave = computed(
  () =>
    Number.isInteger(sortOrder.value) &&
    !busy.value &&
    !previewLoading.value &&
    (orderReady.value || sortOrder.value === row?.sort_order) &&
    (!row || previewData.value?.id === row.id),
);

async function submit() {
  const order = sortOrder.value;
  if (!canSave.value || order === null) return;
  const saved = row
    ? await saveUpdate({
        input_content: inputText.value,
        output_content: outputText.value,
        sort_order: order,
        is_enabled: enabled.value,
      })
    : await saveNew(inputText.value, outputText.value, order, enabled.value);
  if (saved) emit('close');
}
</script>

<template>
  <Dialog
    :visible="true"
    @update:visible="emit('close')"
    modal
    :closable="!busy"
    :close-on-escape="!busy"
    :style="{ width: 'min(60rem, calc(100vw - 2rem))' }"
  >
    <template #header>
      <h3 v-if="!row" class="font-bold">新建测试点</h3>
      <h3 v-else class="font-bold">编辑测试点{{ row?.id }}</h3>
    </template>

    <div class="flex flex-col gap-4">
      <p v-if="previewLoading" role="status">正在加载测试点</p>
      <Button v-else-if="row && previewError" label="重试读取" text @click="edit(row)" />
      <!-- 输入/输出框 -->
      <div class="grid min-w-0 gap-4 sm:grid-cols-2">
        <div class="min-w-0">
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
            v-if="row"
            label="下载输入"
            icon="pi pi-download"
            text
            :disabled="downloading"
            @click="readFile(row, 'in')"
          />
        </div>
        <div class="min-w-0">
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
            v-if="row"
            label="下载输出"
            icon="pi pi-download"
            text
            :disabled="downloading"
            @click="readFile(row, 'out')"
          />
        </div>
      </div>

      <div class="grid min-w-0 gap-4 sm:grid-cols-2">
        <div class="min-w-0">
          <label for="testcase-sort" class="block mb-2">排序</label>
          <InputNumber
            inputId="testcase-sort"
            v-model="sortOrder"
            placeholder="排序"
            class="w-full"
          />
        </div>
        <div class="min-w-0">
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
        <Button label="取消" class="p-button-danger" :disabled="busy" @click="emit('close')" />
      </div>
    </div>
  </Dialog>
</template>
