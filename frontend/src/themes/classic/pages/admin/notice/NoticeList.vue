<template>
  <div class="p-4 min-h-screen">
    <!-- 顶部操作栏 -->
    <div class="flex justify-between items-center mb-4">
      <h1 class="text-2xl font-semibold text-gray-800">通知公告管理</h1>
      <Button
        v-if="notices.canManage.value"
        label="新增通知"
        icon="pi pi-plus"
        class="p-button-primary"
        @click="openCreateDialog"
      />
    </div>

    <!-- 数据表格 -->
    <div class="card shadow-lg rounded-lg">
      <DataTable
        ref="dt"
        :value="notices.rows.data.value?.items ?? []"
        paginator
        lazy
        :rows="notices.pageSize"
        :first="(notices.page.value - 1) * notices.pageSize"
        :totalRecords="notices.rows.data.value?.total ?? 0"
        paginatorTemplate="FirstPageLink PrevPageLink PageLinks NextPageLink LastPageLink CurrentPageReport"
        currentPageReportTemplate="显示 {first} 到 {last} 共 {totalRecords} 条"
        @page="onPage"
      >
        <Column field="title" header="标题" class="font-medium"></Column>
        <Column field="author" header="发布人" class="text-gray-600">
          <template #body="{ data }">
            {{ data.author?.nickname || data.author?.username || '' }}
          </template>
        </Column>
        <Column field="created_at" header="发布时间">
          <template #body="{ data }">
            {{ formatDate(data.created_at) }}
          </template>
        </Column>
        <Column field="lastUpdater" header="最后更新人"></Column>
        <Column field="updated_at" header="更新时间">
          <template #body="{ data }">
            {{ formatDate(data.updated_at) }}
          </template>
        </Column>
        <Column headerStyle="width: 8rem">
          <template #body="{ data }">
            <div v-if="notices.canManage.value" class="flex space-x-2">
              <Button
                icon="pi pi-pencil"
                class="p-button-rounded p-button-success p-button-text"
                @click="onEditOpen(data)"
              />
              <Button
                icon="pi pi-trash"
                class="p-button-rounded p-button-danger p-button-text"
                @click="onDelete(data.id)"
              />
            </div>
          </template>
        </Column>
      </DataTable>
    </div>

    <!-- 新增创建对话框 -->
    <Dialog v-model:visible="addDialog" header="新建通知" :modal="true" class="w-full max-w-6xl">
      <div class="p-fluid grid gap-4">
        <div class="field col-12">
          <label class="block mb-2 font-medium">标题</label>
          <InputText
            v-model.trim="newNotice.title"
            class="w-full"
            autofocus
            placeholder="请输入标题"
            required
          />
        </div>

        <div class="field col-12">
          <label class="block mb-2 font-medium">内容</label>
          <MdEditor
            :id="createEditorId"
            v-model="newNotice.content"
            class="prose max-w-full border rounded-lg"
            :toolbarsExclude="['save', 'github', 'mermaid', 'katex', 'fullscreen', 'prettier']"
            previewTheme="vuepress"
            :max-length="10000"
            :page-fullscreen="false"
            no-mermaid
            no-katex
            no-highlight
            no-prettier
            no-upload-img
          />
        </div>

        <div class="col-12 flex justify-end gap-3 mt-4">
          <Button label="取消" class="p-button-text" @click="addDialog = false" />
          <Button
            label="创建"
            icon="pi pi-check"
            class="p-button-primary"
            :loading="notices.action.busy.value"
            @click="createNotice"
          />
        </div>
      </div>
    </Dialog>

    <!-- 修改编辑界面保存逻辑 -->
    <Dialog v-model:visible="editDialog" header="编辑通知" :modal="true" class="w-full max-w-6xl">
      <div class="p-fluid grid gap-4">
        <div class="field col-12">
          <label class="block mb-2 font-medium">标题</label>
          <InputText
            v-model.trim="selectedNotice.title"
            class="w-full"
            autofocus
            placeholder="请输入标题"
            required
          />
        </div>
        <!-- 原有内容不变 -->
        <div class="field col-12">
          <label class="block mb-2 font-medium">内容</label>
          <MdEditor
            :id="editEditorId"
            v-model="selectedNotice.content"
            class="prose max-w-full border rounded-lg"
            :toolbars="[
              'bold',
              'italic',
              'strikeThrough',
              '-',
              'title',
              'sub',
              'code',
              'link',
              'image',
              '-',
              'preview',
            ]"
            previewTheme="github"
            placeholder="请输入详细通知内容..."
            no-mermaid
            no-katex
            no-highlight
            no-prettier
            no-upload-img
          />
        </div>
        <!-- 原有内容不变 -->
        <div class="col-12 flex justify-end gap-3 mt-4">
          <Button label="取消" class="p-button-text" @click="editDialog = false" />
          <Button
            label="保存"
            icon="pi pi-check"
            class="p-button-primary"
            :loading="notices.action.busy.value"
            @click="saveNotice"
          />
        </div>
      </div>
    </Dialog>
  </div>
</template>
<script lang="ts" setup>
import { onScopeDispose, reactive, ref } from 'vue';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import Dialog from 'primevue/dialog';
import InputText from 'primevue/inputtext';
import { MdEditor } from 'md-editor-v3';
import 'md-editor-v3/lib/style.css';
import { useAdminNotices } from '@/features/admin/notices';
import type { Notice } from '@/features/admin/noticesApi';
import { renderNoticeMarkdown } from '@/features/portal/markdown';
import { registerMarkdownPreview } from '@/themes/classic/components/markdownPreview';

const createEditorId = 'admin-notice-create-editor';
const editEditorId = 'admin-notice-edit-editor';
onScopeDispose(registerMarkdownPreview(createEditorId, renderNoticeMarkdown));
onScopeDispose(registerMarkdownPreview(editEditorId, renderNoticeMarkdown));

const notices = useAdminNotices();
const selectedNotice = reactive({ title: '', content: '' });
const selectedNoticeId = ref<number>();
const editDialog = ref(false);
const formatDate = (value: string) => {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return '';
  const pad = (part: number) => String(part).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
};

const addDialog = ref(false);
const newNotice = reactive({ title: '', content: '' });

function openCreateDialog() {
  newNotice.title = '';
  newNotice.content = '';
  addDialog.value = true;
}

async function createNotice() {
  if (!newNotice.title.trim() || !newNotice.content.trim()) return;
  if (await notices.create({ title: newNotice.title, content: newNotice.content })) {
    addDialog.value = false;
  }
}

function onEditOpen(notice: Notice) {
  selectedNoticeId.value = notice.id;
  selectedNotice.title = notice.title;
  selectedNotice.content = notice.content;
  editDialog.value = true;
}

async function onDelete(id: number) {
  await notices.remove(id);
}

async function saveNotice() {
  if (
    selectedNoticeId.value === undefined ||
    !selectedNotice.title.trim() ||
    !selectedNotice.content.trim()
  )
    return;
  if (
    await notices.update(selectedNoticeId.value, {
      title: selectedNotice.title,
      content: selectedNotice.content,
    })
  ) {
    editDialog.value = false;
  }
}

function onPage(event: { page: number }) {
  void notices.setPage(event.page + 1);
}
</script>
<style scoped>
:deep(.p-datatable) th {
  @apply bg-gray-50 font-semibold text-gray-700;
}

:deep(.p-paginator) {
  @apply rounded-b-lg border-t-0;
}

.p-fluid .field label {
  @apply text-gray-700;
}

:deep(.p-dialog-content) {
  @apply bg-white rounded-b-lg;
}

::v-deep(svg.md-editor-icon) {
  width: 23px !important;
  height: 23px !important;
}
</style>
