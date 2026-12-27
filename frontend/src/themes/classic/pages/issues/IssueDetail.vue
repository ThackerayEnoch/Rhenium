<script setup lang="ts">
import { onScopeDispose, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { MdEditor, MdPreview } from 'md-editor-v3';
import type { ToolbarNames } from 'md-editor-v3';
import 'md-editor-v3/lib/style.css';
import Avatar from 'primevue/avatar';
import Button from 'primevue/button';
import Card from 'primevue/card';
import Dialog from 'primevue/dialog';
import ProgressSpinner from 'primevue/progressspinner';
import Select from 'primevue/select';
import Tag from 'primevue/tag';
import { useNotify } from '@/shared/notify';
import type { CreateIssue } from '@/features/issues/api';
import { useIssueDetail } from '@/features/issues/detail';
import { renderIssueMarkdown } from '@/features/issues/images';
import {
  registerIndexedMarkdownPreview,
  registerMarkdownPreview,
} from '../../components/markdownPreview';
import IssueForm from './IssueForm.vue';
import { authorName, formatDate, priorityOptions, statusOptions } from './presentation';

const route = useRoute();
const router = useRouter();
const notify = useNotify();
const {
  id,
  issue,
  authors,
  authorAvatars,
  currentUserAvatar,
  loading: isloading,
  failure,
  load,
  busy,
  user,
  manage,
  closed,
  canEdit,
  canComment,
  feedbackStatus,
  ownsOpenIssue,
  update,
  remove,
  removeComment,
  newComment,
  images,
  submitComment,
} = useIssueDetail();
const editing = ref(false);
const editingBusy = ref(false);
const commenting = ref(false);
const deletion = ref<{ issue: true } | { commentId: number }>();
const failedAvatars = ref(new Set<string>());

function resolvedAvatar(url: string | null | undefined) {
  return url && !failedAvatars.value.has(url) ? url : undefined;
}

function markAvatarFailed(url: string | null | undefined) {
  if (!url || failedAvatars.value.has(url)) return;
  const next = new Set(failedAvatars.value);
  next.add(url);
  failedAvatars.value = next;
}
const toolbars: ToolbarNames[] = [
  'bold',
  'underline',
  'italic',
  'strikeThrough',
  'sub',
  'sup',
  'codeRow',
  'link',
  'table',
  'image',
  'code',
  'prettier',
];
const detailSeverities = ['info', 'primary', 'success', 'success', 'danger'];

function statusSeverityMap(status: number) {
  return detailSeverities[status];
}
function statusValueMap(status: number) {
  return statusOptions[status]?.label;
}

onScopeDispose(registerMarkdownPreview('issue-detail-content', renderIssueMarkdown));
onScopeDispose(registerMarkdownPreview('issue-comment-editor', images.render));
registerIndexedMarkdownPreview('issue-detail-comment', renderIssueMarkdown);

watch([id, () => user.value?.id], () => {
  editing.value = false;
  deletion.value = undefined;
  failedAvatars.value = new Set();
});

async function changeStatus(status: number) {
  if (await update({ status })) notify.success('已更新反馈状态');
}

async function saveEdit(body: CreateIssue) {
  const { priority, ...fields } = body;
  const saved = await update(manage.value ? { ...fields, priority } : fields);
  if (saved) notify.success('反馈已保存。');
  return saved;
}

async function sendComment() {
  if (commenting.value) return;
  commenting.value = true;
  try {
    if (await submitComment()) notify.success('评论已提交');
  } finally {
    commenting.value = false;
  }
}

async function confirmDelete() {
  const target = deletion.value;
  if (!target) return;
  if ('issue' in target ? await remove() : await removeComment(target.commentId)) {
    if ('issue' in target) void router.push({ name: 'Issues' });
    notify.success('已删除');
    deletion.value = undefined;
  }
}
watch(
  feedbackStatus,
  (state) => {
    if (manage.value) return;
    if (state === 'closed') notify.warn('当前暂不允许提交或修改问题反馈。');
    if (state === 'failed') notify.error('暂时无法读取反馈设置，请重试。');
  },
  { immediate: true },
);
</script>

<template>
  <div v-if="isloading" class="flex flex-col items-center justify-center h-screen">
    <ProgressSpinner
      style="width: 50px; height: 50px"
      strokeWidth="8"
      fill="transparent"
      animationDuration=".5s"
      aria-label="加载反馈"
    />
    <span class="mt-2 text-gray-500">加载数据中...</span>
  </div>
  <div v-else-if="!issue" class="w-full mx-auto p-0">
    <Card>
      <template #title>{{ failure === 'missing' ? '反馈不存在' : '获取反馈失败' }}</template>
      <template #content>
        <Button v-if="failure === 'network'" label="重试" text @click="load" />
        <RouterLink :to="{ name: 'Issues' }">返回反馈列表</RouterLink>
      </template>
    </Card>
  </div>
  <div v-else class="w-full mx-auto p-0">
    <Card>
      <!-- 头部 -->
      <template #title>
        <div
          class="flex flex-col items-start gap-2 md:flex-row md:items-center md:justify-between md:gap-0"
        >
          <div class="space-y-2">
            <h1 class="text-2xl font-bold">
              {{ issue.title }} <span class="text-gray-500">#{{ issue.id }}</span>
            </h1>
            <div class="flex items-center gap-2 text-sm text-gray-600">
              <Tag
                :severity="statusSeverityMap(issue.status)"
                :value="statusValueMap(issue.status)"
              />
              <RouterLink
                :to="{ name: 'User', params: { userId: issue.user_id } }"
                class="inline-flex items-center gap-1.5 hover:text-primary hover:underline"
              >
                <Avatar
                  v-if="resolvedAvatar(authorAvatars.get(issue.user_id))"
                  :image="resolvedAvatar(authorAvatars.get(issue.user_id))"
                  shape="circle"
                  class="!h-6 !w-6 shrink-0"
                  @error="markAvatarFailed(authorAvatars.get(issue.user_id))"
                />
                <Avatar v-else icon="pi pi-user" shape="circle" class="!h-6 !w-6 shrink-0" />
                <span>{{ authorName(issue) }}</span>
              </RouterLink>
              <span>创建于 {{ formatDate(issue.created_at) }}</span>
            </div>
          </div>
          <div v-if="canEdit" class="flex flex-wrap gap-2 md:block md:space-x-2">
            <Button
              v-if="issue.is_visible"
              label="设置为隐藏"
              icon="pi pi-eye-slash"
              class="p-button-outlined p-button-secondary"
              :disabled="busy"
              @click="update({ is_visible: false })"
            />
            <Button
              v-else
              label="设为公开"
              icon="pi pi-eye"
              class="p-button-outlined p-button-secondary"
              :disabled="busy"
              @click="update({ is_visible: true })"
            />
            <Select
              v-if="manage"
              :model-value="issue.status"
              :options="statusOptions"
              optionLabel="label"
              optionValue="value"
              @update:model-value="changeStatus"
              class="w-40"
              size="small"
              aria-label="选择状态"
              placeholder="选择状态"
              :disabled="busy"
            />
            <Button
              label="编辑"
              icon="pi pi-pencil"
              outlined
              :disabled="busy"
              @click="editing = true"
            />
            <Button
              v-if="ownsOpenIssue && !manage"
              label="关闭反馈"
              icon="pi pi-lock"
              outlined
              severity="secondary"
              :disabled="busy || feedbackStatus !== 'open'"
              @click="changeStatus(4)"
            />
            <Button
              v-if="manage"
              label="删除反馈"
              icon="pi pi-trash"
              severity="danger"
              outlined
              :disabled="busy"
              @click="deletion = { issue: true }"
            />
          </div>
        </div>
      </template>

      <template #content>
        <div class="grid md:grid-cols-12 gap-6">
          <!-- 主内容 -->
          <div class="md:col-span-8 space-y-6">
            <!-- 问题正文 -->
            <div class="shadow-none p-0 mt-2 mb-4 border rounded">
              <MdPreview
                no-mermaid
                no-katex
                no-highlight
                id="issue-detail-content"
                :modelValue="issue.description ?? ''"
                theme="light"
              />
            </div>

            <!-- 评论列表 -->
            <div v-for="comment in issue.comments" :key="comment.id">
              <div class="flex gap-3">
                <RouterLink
                  :to="{ name: 'User', params: { userId: comment.user_id } }"
                  class="shrink-0 self-start"
                  :aria-label="`查看 ${authors.get(comment.user_id) || `用户 #${comment.user_id}`} 的个人主页`"
                >
                  <Avatar
                    v-if="resolvedAvatar(authorAvatars.get(comment.user_id))"
                    :image="resolvedAvatar(authorAvatars.get(comment.user_id))"
                    shape="circle"
                    size="large"
                    @error="markAvatarFailed(authorAvatars.get(comment.user_id))"
                  />
                  <Avatar v-else icon="pi pi-user" shape="circle" size="large" />
                </RouterLink>
                <div class="flex-1 border p-4 rounded">
                  <div class="flex items-center gap-2 mb-2">
                    <RouterLink
                      :to="{ name: 'User', params: { userId: comment.user_id } }"
                      class="font-semibold hover:text-primary hover:underline"
                    >
                      {{ authors.get(comment.user_id) || `用户 #${comment.user_id}` }}
                    </RouterLink>
                    <span class="text-xs text-gray-500">{{ formatDate(comment.created_at) }}</span>
                    <Button
                      v-if="manage"
                      icon="pi pi-trash"
                      text
                      severity="danger"
                      :aria-label="`删除评论 ${comment.id}`"
                      :disabled="busy"
                      @click="deletion = { commentId: comment.id }"
                    />
                  </div>
                  <MdPreview
                    no-mermaid
                    no-katex
                    no-highlight
                    :id="`issue-detail-comment-${comment.id}`"
                    :modelValue="comment.content"
                    theme="light"
                  />
                </div>
              </div>
            </div>

            <!-- 新增评论 -->
            <div class="shadow-none flex gap-3">
              <Avatar
                v-if="resolvedAvatar(currentUserAvatar)"
                :image="resolvedAvatar(currentUserAvatar)"
                shape="circle"
                size="large"
                class="shrink-0"
                @error="markAvatarFailed(currentUserAvatar)"
              />
              <Avatar v-else icon="pi pi-user" shape="circle" size="large" class="shrink-0" />
              <div class="flex-1 border p-4 rounded">
                <span v-if="canComment" class="font-bold">添加评论</span>
                <MdEditor
                  no-mermaid
                  no-katex
                  no-highlight
                  v-if="canComment"
                  id="issue-comment-editor"
                  :disabled="busy"
                  v-model:model-value="newComment"
                  style="max-height: 250px"
                  class="mt-2"
                  theme="light"
                  placeholder="请输入您的评论..."
                  @on-upload-img="images.stage"
                  :toolbars="toolbars"
                />
                <small v-if="canComment"
                  >上传后的图片可通过其地址公开访问，包括隐藏反馈中的图片。</small
                >
                <div
                  v-if="!canComment && (closed || feedbackStatus !== 'open')"
                  class="mt-2 p-4 bg-gray-100 text-gray-500 rounded"
                >
                  {{
                    closed
                      ? '该问题已关闭，无法添加评论。'
                      : feedbackStatus === 'failed'
                        ? '暂时无法读取反馈设置，请重试。'
                        : '当前暂不允许提交评论。'
                  }}
                </div>
                <div class="mt-4 flex justify-end">
                  <Button
                    v-if="closed && manage"
                    label="重新打开"
                    :disabled="busy"
                    class="p-button-outlined mr-2 p-button-secondary"
                    icon="pi pi-refresh"
                    @click="changeStatus(0)"
                  />
                  <Button
                    v-if="user"
                    label="提交评论"
                    icon="pi pi-send"
                    :loading="commenting"
                    @click="sendComment"
                    :disabled="!canComment || busy"
                  />
                </div>
              </div>
            </div>
          </div>

          <!-- 侧边栏 -->
          <div class="md:col-span-4 space-y-4">
            <Card class="shadow-none border">
              <template #title>Details</template>
              <template #content>
                <ul class="space-y-3 text-sm">
                  <li class="flex items-center gap-2">
                    <i class="pi pi-user"></i>
                    <span>提交者: {{ authorName(issue) }}</span>
                  </li>
                  <li class="flex items-center gap-2">
                    <i class="pi pi-tag"></i>
                    <div class="flex flex-wrap gap-2">
                      <Tag
                        v-for="label in issue.tags"
                        :key="label.id"
                        :value="label.name"
                        severity="info"
                      />
                    </div>
                  </li>
                </ul>
              </template>
            </Card>
          </div>
        </div>
      </template>
    </Card>
    <Dialog
      v-model:visible="editing"
      modal
      header="编辑反馈"
      class="w-full max-w-3xl"
      :closable="!editingBusy"
      :closeOnEscape="!editingBusy"
      :dismissableMask="false"
    >
      <IssueForm
        v-if="editing"
        :initial="issue"
        :manage="manage"
        :save="saveEdit"
        @busy="editingBusy = $event"
        @cancel="editing = false"
        @saved="editing = false"
      >
        <template #priority="{ model, formId, busy: saving }">
          <label :for="`${formId}-priority`" class="block text-sm font-medium mb-2">优先级</label>
          <Select
            :inputId="`${formId}-priority`"
            v-model="model.priority"
            :options="priorityOptions"
            optionLabel="label"
            optionValue="value"
            class="w-full"
            :disabled="saving"
          />
        </template>
      </IssueForm>
    </Dialog>
    <Dialog
      :visible="deletion !== undefined"
      @update:visible="
        (visible) => {
          if (!visible) deletion = undefined;
        }
      "
      modal
      header="确认删除"
      :closable="!busy"
      :closeOnEscape="!busy"
    >
      <p>{{ deletion && 'issue' in deletion ? '删除这条反馈及其评论？' : '删除这条评论？' }}</p>
      <template #footer>
        <Button label="取消" severity="secondary" :disabled="busy" @click="deletion = undefined" />
        <Button label="删除" severity="danger" :loading="busy" @click="confirmDelete" />
      </template>
    </Dialog>
  </div>
</template>

<style scoped>
/* 自定义滚动条样式 */
:deep(.md-editor-preview-wrapper) {
  max-height: 500px;
  overflow-y: auto;
}

/* Timeline样式增强 */
:deep(.p-timeline-event-connector) {
  @apply bg-gray-200;
}

:deep(svg.md-editor-icon) {
  width: 23px !important;
  height: 23px !important;
}
</style>
