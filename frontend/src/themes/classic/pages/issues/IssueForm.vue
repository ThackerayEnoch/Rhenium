<script setup lang="ts">
import { onScopeDispose, ref } from 'vue';
import { MdEditor, MdPreview } from 'md-editor-v3';
import type { ToolbarNames } from 'md-editor-v3';
import 'md-editor-v3/lib/style.css';
import Button from 'primevue/button';
import InputText from 'primevue/inputtext';
import MultiSelect from 'primevue/multiselect';
import type { CreateIssue, Issue } from '@/features/issues/api';
import { useIssueForm } from '@/features/issues/form';
import { useIssueTags } from '@/features/issues/catalog';
import { registerMarkdownPreview } from '../../components/markdownPreview';

const {
  initial,
  save,
  manage = false,
} = defineProps<{
  initial?: Issue;
  manage?: boolean;
  save: (body: CreateIssue) => Promise<boolean>;
}>();
const emit = defineEmits<{ cancel: []; saved: []; busy: [busy: boolean] }>();
const { tags: availableLabels, tagsFailed, loadTags } = useIssueTags();
const {
  formData,
  errors,
  submitting: isSubmitting,
  error,
  images,
  policyStatus,
  retryPolicy,
  validateField,
  submit,
} = useIssueForm(initial, save, manage);
const formId = initial ? 'issue-edit' : 'issue-create';
const editorId = `${formId}-editor`;
const previewId = `${formId}-preview`;
const isPreview = ref(false);
const toolbars: ToolbarNames[] = [
  'bold',
  'underline',
  'italic',
  'strikeThrough',
  'codeRow',
  'link',
  'table',
  'image',
  'code',
  'prettier',
  'pageFullscreen',
];
onScopeDispose(registerMarkdownPreview(editorId, images.render));
onScopeDispose(registerMarkdownPreview(previewId, images.render));
defineExpose({ formData, isSubmitting, formId });

async function submitForm() {
  if (isSubmitting.value) return;
  emit('busy', true);
  try {
    if (await submit()) emit('saved');
  } finally {
    emit('busy', false);
  }
}
</script>

<template>
  <form @submit.prevent="submitForm" class="space-y-6" :id="formId">
    <!-- 标题输入 -->
    <div>
      <label :for="`${formId}-title`" class="block text-sm font-medium mb-2">标题</label>
      <InputText
        :id="`${formId}-title`"
        v-model="formData.title"
        class="w-full"
        :disabled="isSubmitting"
        :class="{ 'p-invalid': errors.title }"
        @blur="validateField('title')"
      />
      <small v-if="errors.title" class="p-error">{{ errors.title }}</small>
    </div>

    <!-- Markdown编辑器 -->
    <div>
      <div class="flex justify-between items-center mb-2">
        <label class="text-sm font-medium">详细描述</label>
        <div class="space-x-2">
          <Button
            label="预览"
            class="p-button-text p-button-sm"
            :class="{ 'text-primary': isPreview }"
            @click="isPreview = true"
          />
          <Button
            label="编辑"
            class="p-button-text p-button-sm"
            :class="{ 'text-primary': !isPreview }"
            @click="isPreview = false"
          />
        </div>
      </div>
      <div v-show="!isPreview">
        <MdEditor
          no-mermaid
          no-katex
          no-highlight
          v-model="formData.description"
          :id="editorId"
          theme="light"
          :disabled="isSubmitting"
          placeholder="请详细描述您的问题..."
          :toolbars="toolbars"
          class="markdown-editor"
          @on-upload-img="images.stage"
        />
        <small v-if="errors.description" role="alert" class="p-error">{{
          errors.description
        }}</small>
      </div>
      <div v-show="isPreview" class="preview-container border p-4 rounded">
        <MdPreview
          no-mermaid
          no-katex
          no-highlight
          :id="previewId"
          :modelValue="formData.description"
          theme="light"
        />
      </div>
      <small>上传后的图片可通过其地址公开访问，包括隐藏反馈中的图片。</small>
    </div>

    <!-- 标签选择 -->
    <div>
      <label :for="`${formId}-tags`" class="block text-sm font-medium mb-2">标签</label>
      <MultiSelect
        v-model="formData.tag_ids"
        :inputId="`${formId}-tags`"
        :options="availableLabels"
        :disabled="isSubmitting || tagsFailed"
        optionLabel="name"
        optionValue="id"
        display="chip"
        class="w-full"
      />
      <small v-if="tagsFailed" role="alert">
        标签加载失败。<Button label="重试" text @click="loadTags" />
      </small>
    </div>

    <template v-if="initial && manage">
      <slot name="priority" :model="formData" :form-id="formId" :busy="isSubmitting" />
    </template>
    <p v-if="error || images.error.value" role="alert">{{ error || images.error.value }}</p>
    <Button
      v-if="policyStatus !== 'open'"
      label="重新读取设置"
      text
      size="small"
      @click="retryPolicy"
    />

    <!-- 提交按钮 -->
    <div class="flex justify-end gap-2">
      <Button label="取消" severity="secondary" :disabled="isSubmitting" @click="emit('cancel')" />
      <Button
        type="submit"
        :label="initial ? '保存修改' : '提交反馈'"
        icon="pi pi-send"
        :loading="isSubmitting"
      />
    </div>
  </form>
</template>

<style scoped>
.markdown-editor {
  min-height: 400px;
}
.preview-container {
  min-height: 400px;
  background: var(--surface-card);
}
:deep(.md-editor-preview-wrapper) {
  max-height: 500px;
  overflow-y: auto;
}
</style>
