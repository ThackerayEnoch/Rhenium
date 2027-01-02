<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue';
import { MdEditor, MdPreview } from 'md-editor-v3';
import 'md-editor-v3/lib/style.css';
import 'md-editor-v3/lib/preview.css';
import Button from 'primevue/button';
import ConfirmDialog from 'primevue/confirmdialog';
import Dialog from 'primevue/dialog';
import InputText from 'primevue/inputtext';
import Tag from 'primevue/tag';
import { useConfirm } from 'primevue/useconfirm';
import { useApiClient } from '@/api/client';
import { isAuthHandled } from '@/api/errors';
import { useAuthSession } from '@/features/auth/injection';
import {
  createContestAnnouncement,
  deleteContestAnnouncement,
  updateContestAnnouncement,
  type ContestAnnouncement,
} from '@/features/contests/api';
import { useContestAnnouncements } from '@/features/contests/announcements';
import { renderContestMarkdown } from '@/features/contests/markdown';
import { contestError } from '@/features/contests/resource';
import { useNotify } from '@/shared/notify';
import {
  registerIndexedMarkdownPreview,
  registerMarkdownPreview,
} from '../../components/markdownPreview';
import { layoutConfig } from '../../layout/layout';
import { formatDate } from './presentation';

const { contestId, canManage = false } = defineProps<{
  contestId: number;
  canManage?: boolean;
}>();
const emit = defineEmits<{ loaded: [rows: ContestAnnouncement[]] }>();

const client = useApiClient();
const auth = useAuthSession();
const notify = useNotify();
const confirm = useConfirm();

const {
  data: notifications,
  failure,
  loading,
  reload,
  authors,
} = useContestAnnouncements(() => contestId);

let disposed = false;

function syncVisibleAnnouncements() {
  if (disposed || failure.value || notifications.value === undefined) return;
  if (typeof document !== 'undefined' && document.visibilityState === 'hidden') return;
  emit('loaded', notifications.value);
}

watch([notifications, failure], () => syncVisibleAnnouncements(), { immediate: true });

function handleVisibilityChange() {
  if (typeof document !== 'undefined' && document.visibilityState === 'visible') {
    syncVisibleAnnouncements();
  }
}
if (typeof document !== 'undefined') {
  document.addEventListener('visibilitychange', handleVisibilityChange);
}

registerIndexedMarkdownPreview('contest-announcement', renderContestMarkdown);
const unregisterEditor = registerMarkdownPreview(
  'contest-announcement-editor',
  renderContestMarkdown,
);
onScopeDispose(() => {
  disposed = true;
  unregisterEditor();
  if (typeof document !== 'undefined') {
    document.removeEventListener('visibilitychange', handleVisibilityChange);
  }
});

const canPublish = computed(() => {
  if (!canManage) return false;
  const perms = auth.state.user?.perms ?? [];
  return perms.includes('contest:update') || perms.includes('contest:update:all');
});

const editorOpen = ref(false);
const editingId = ref<number>();
const draftTitle = ref('');
const draftContent = ref('');
const saving = ref(false);
const deletingId = ref<number>();
const mutationBusy = computed(() => saving.value || deletingId.value !== undefined);

function openCreate() {
  if (mutationBusy.value) return;
  editingId.value = undefined;
  draftTitle.value = '';
  draftContent.value = '';
  editorOpen.value = true;
}

function openEdit(note: ContestAnnouncement) {
  if (mutationBusy.value) return;
  editingId.value = note.id;
  draftTitle.value = note.title;
  draftContent.value = note.content;
  editorOpen.value = true;
}

function closeEditor() {
  if (saving.value) return;
  editorOpen.value = false;
}

async function saveAnnouncement() {
  const title = draftTitle.value.trim();
  const content = draftContent.value.trim();
  if (!title) {
    notify.warn('请输入公告标题。');
    return;
  }
  if (!content) {
    notify.warn('请输入公告内容。');
    return;
  }
  if (saving.value) return;
  saving.value = true;
  try {
    if (editingId.value !== undefined) {
      await updateContestAnnouncement(
        contestId,
        editingId.value,
        { title, content: draftContent.value },
        client,
      );
      notify.success('比赛公告已更新。');
    } else {
      await createContestAnnouncement(contestId, { title, content: draftContent.value }, client);
      notify.success('比赛公告已发布。');
    }
    if (disposed) return;
    editorOpen.value = false;
    await reload();
  } catch (reason) {
    if (!disposed && !isAuthHandled(reason)) notify.error(contestError(reason));
  } finally {
    if (!disposed) saving.value = false;
  }
}

function confirmDelete(note: ContestAnnouncement) {
  if (mutationBusy.value) return;
  confirm.require({
    group: 'contest-announcements',
    header: '删除比赛公告',
    message: `确定删除公告「${note.title}」吗？删除后参赛者将不再看到该公告。`,
    icon: 'pi pi-exclamation-triangle',
    acceptLabel: '删除',
    rejectLabel: '取消',
    acceptProps: { severity: 'danger' },
    rejectProps: { severity: 'secondary', text: true },
    accept: async () => {
      if (disposed || deletingId.value !== undefined) return;
      deletingId.value = note.id;
      try {
        await deleteContestAnnouncement(contestId, note.id, client);
        if (disposed) return;
        notify.success('公告已删除。');
        await reload();
      } catch (reason) {
        if (!disposed && !isAuthHandled(reason)) notify.error(contestError(reason));
      } finally {
        if (!disposed) deletingId.value = undefined;
      }
    },
  });
}
</script>

<template>
  <div
    class="flex min-h-[500px] w-full flex-col rounded-xl border border-surface-200 bg-surface-0 shadow-sm dark:border-surface-800 dark:bg-surface-900"
  >
    <ConfirmDialog group="contest-announcements" />

    <!-- Header -->
    <div
      class="flex flex-wrap items-center justify-between gap-3 border-b border-surface-200 px-5 py-4 dark:border-surface-800"
    >
      <div class="flex items-center gap-3">
        <span
          class="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-blue-500/10 text-blue-600 dark:bg-blue-400/15 dark:text-blue-400"
          aria-hidden="true"
        >
          <i class="pi pi-megaphone text-base" />
        </span>
        <div>
          <div class="flex items-center gap-2">
            <h2 class="text-base font-semibold text-color">比赛公告</h2>
            <Tag
              v-if="notifications"
              :value="`${notifications.length} 条`"
              severity="secondary"
              class="!text-xs tabular-nums"
            />
          </div>
          <p class="mt-0.5 text-xs text-muted-color">
            {{
              canPublish ? '管理员可随时发布、编辑或删除比赛通知' : '比赛期间的重要通知与勘误说明'
            }}
          </p>
        </div>
      </div>

      <div class="flex items-center gap-2">
        <Button
          type="button"
          icon="pi pi-refresh"
          label="刷新"
          severity="secondary"
          text
          size="small"
          :loading="loading"
          @click="reload()"
        />
        <Button
          v-if="canPublish"
          type="button"
          icon="pi pi-plus"
          label="发布公告"
          size="small"
          :disabled="mutationBusy"
          @click="openCreate"
        />
      </div>
    </div>

    <!-- Content Area -->
    <div class="flex-1 space-y-4 overflow-y-auto p-5">
      <div v-if="failure" class="flex items-center justify-center gap-2 py-8">
        <span class="text-sm text-muted-color">公告加载失败</span>
        <Button label="重试" size="small" severity="secondary" outlined @click="reload()" />
      </div>

      <div
        v-else-if="!loading && !notifications?.length"
        class="flex flex-col items-center justify-center gap-2 rounded-xl border border-dashed border-surface-200 py-16 text-center text-muted-color dark:border-surface-800"
      >
        <i class="pi pi-inbox text-3xl opacity-45" aria-hidden="true" />
        <p class="text-sm font-medium text-color">暂无比赛公告</p>
        <p class="text-xs text-muted-color">
          {{
            canPublish ? '点击右上角“发布公告”向所有参赛者广播消息' : '管理员发布公告后会显示在这里'
          }}
        </p>
        <Button
          v-if="canPublish"
          type="button"
          icon="pi pi-plus"
          label="发布第一条公告"
          size="small"
          outlined
          class="mt-2"
          :disabled="mutationBusy"
          @click="openCreate"
        />
      </div>

      <article
        v-for="note in notifications"
        :key="note.id"
        class="rounded-xl border border-surface-200/90 bg-surface-50/50 p-4 transition-shadow duration-200 hover:shadow-md dark:border-surface-800 dark:bg-surface-800/40"
      >
        <div class="flex flex-wrap items-start justify-between gap-3">
          <div class="min-w-0 flex-1">
            <h3 class="break-words text-base font-semibold text-color">{{ note.title }}</h3>
            <div class="mt-1 flex flex-wrap items-center gap-2 text-xs text-muted-color">
              <span class="inline-flex items-center gap-1 tabular-nums">
                <i class="pi pi-clock text-[11px]" aria-hidden="true" />
                {{ formatDate(note.created_at) }}
              </span>
              <span v-if="authors.get(note.author_id)" class="inline-flex items-center gap-1">
                <i class="pi pi-user text-[11px]" aria-hidden="true" />
                {{ authors.get(note.author_id) }}
              </span>
            </div>
          </div>

          <div v-if="canPublish" class="flex shrink-0 items-center gap-1">
            <Button
              type="button"
              icon="pi pi-pencil"
              label="编辑"
              severity="secondary"
              text
              size="small"
              :disabled="mutationBusy"
              :aria-label="`编辑公告 ${note.title}`"
              @click="openEdit(note)"
            />
            <Button
              type="button"
              icon="pi pi-trash"
              label="删除"
              severity="danger"
              text
              size="small"
              :loading="deletingId === note.id"
              :disabled="mutationBusy"
              :aria-label="`删除公告 ${note.title}`"
              @click="confirmDelete(note)"
            />
          </div>
        </div>

        <div class="mt-3 text-sm leading-relaxed text-color">
          <MdPreview
            :id="`contest-announcement-${note.id}`"
            no-mermaid
            no-katex
            no-highlight
            :modelValue="note.content"
            :theme="layoutConfig.darkTheme ? 'dark' : 'light'"
            class="!bg-transparent !p-0"
          />
        </div>
      </article>
    </div>

    <!-- Publish / Edit Dialog -->
    <Dialog
      v-model:visible="editorOpen"
      :header="editingId !== undefined ? '编辑比赛公告' : '发布比赛公告'"
      modal
      :closable="!saving"
      :close-on-escape="!saving"
      :draggable="false"
      :style="{ width: '48rem', maxWidth: '94vw' }"
      :close-button-props="{ 'aria-label': '关闭' }"
    >
      <form class="flex flex-col gap-4" @submit.prevent="saveAnnouncement">
        <div class="flex flex-col gap-1.5">
          <label for="announcement-title" class="text-sm font-medium text-color">
            <span class="text-red-500">*</span> 公告标题
          </label>
          <InputText
            id="announcement-title"
            v-model="draftTitle"
            maxlength="255"
            placeholder="例如：B 题样例说明更新"
            class="w-full"
            :disabled="saving"
            required
          />
        </div>

        <div class="flex flex-col gap-1.5">
          <label class="text-sm font-medium text-color">
            <span class="text-red-500">*</span> 公告内容（支持 Markdown）
          </label>
          <div class="overflow-hidden rounded-xl border border-surface-200 dark:border-surface-700">
            <MdEditor
              id="contest-announcement-editor"
              v-model="draftContent"
              :disabled="saving"
              no-mermaid
              no-katex
              no-highlight
              :theme="layoutConfig.darkTheme ? 'dark' : 'light'"
              :toolbars-exclude="['save', 'github', 'mermaid', 'katex']"
              class="!h-[280px] !border-none"
              placeholder="输入要通知给参赛者的内容..."
            />
          </div>
        </div>

        <div
          class="flex items-center justify-end gap-2 border-t border-surface-200 pt-3 dark:border-surface-800"
        >
          <Button
            type="button"
            label="取消"
            severity="secondary"
            text
            :disabled="saving"
            @click="closeEditor"
          />
          <Button
            type="submit"
            :label="editingId !== undefined ? '保存修改' : '发布公告'"
            icon="pi pi-check"
            :loading="saving"
            :disabled="!draftTitle.trim() || !draftContent.trim() || saving"
          />
        </div>
      </form>
    </Dialog>
  </div>
</template>

<style scoped>
:deep(.md-editor-preview-wrapper) {
  padding: 0;
}

:deep(.md-editor-preview) {
  font-size: 0.9rem;
  line-height: 1.65;
  color: inherit;
}
</style>
