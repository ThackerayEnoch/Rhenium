<script setup lang="ts">
import { computed, nextTick, onScopeDispose, ref, watch } from 'vue';
import { MdEditor, MdPreview } from 'md-editor-v3';
import 'md-editor-v3/lib/style.css';
import 'md-editor-v3/lib/preview.css';
import Badge from 'primevue/badge';
import Button from 'primevue/button';
import Dialog from 'primevue/dialog';
import InputText from 'primevue/inputtext';
import ProgressSpinner from 'primevue/progressspinner';
import Select from 'primevue/select';
import Tag from 'primevue/tag';
import Textarea from 'primevue/textarea';
import type { Contest } from '@/features/contests/api';
import {
  useClarifications,
  type EnrichedClarificationMessage,
  type EnrichedClarificationThread,
} from '@/features/contests/clarifications';
import { renderClarificationMarkdown } from '@/features/contests/markdown';
import { safeAvatarUrl } from '@/features/portal/api';
import {
  registerIndexedMarkdownPreview,
  registerMarkdownPreview,
} from '../../components/markdownPreview';
import { layoutConfig } from '../../layout/layout';
import { formatDate, sequenceLabel } from './presentation';

const { contest, mode = 'route' } = defineProps<{
  contest: Contest;
  mode?: 'route' | 'embedded';
}>();

const emit = defineEmits<{ activity: [] }>();

const {
  isStaff,
  canChangeStatus,
  threadId,
  creating,
  status,
  problemSeq,
  unreadOnly,
  keyword,
  title,
  content,
  problem,
  sending,
  updatingStatus,
  list,
  detail: detailRequest,
  lineup,
  canCompose,
  canReply,
  images,
  selectThread,
  openCompose,
  closeCompose,
  filter,
  send,
  updateStatus,
} = useClarifications(() => contest, {
  mode,
  onActivity: () => emit('activity'),
});

const {
  data: detail,
  loading: detailLoading,
  failure: detailFailure,
  reload: reloadDetail,
} = detailRequest;
const { data: threads, loading: listLoading, failure: listFailure, reload: reloadList } = list;

const statuses = [
  { label: '待回复', value: 0, severity: 'warn' as const },
  { label: '已回复', value: 1, severity: 'success' as const },
  { label: '已关闭', value: 2, severity: 'secondary' as const },
];

const lineupByProblemId = computed(() => {
  const map = new Map<number, { seq: number; title: string }>();
  for (const row of lineup.data.value ?? []) {
    map.set(row.problem_id, { seq: row.display_seq, title: row.title });
  }
  return map;
});

const problemOptions = computed(
  () =>
    lineup.data.value?.map((row) => ({
      seq: row.display_seq,
      label: `${sequenceLabel(row.display_seq)}. ${row.title}`,
    })) ?? [],
);

function threadUnreadCount(thread: EnrichedClarificationThread) {
  return isStaff.value ? thread.admin_unread_count : thread.user_unread_count;
}

function threadAskerLabel(thread: EnrichedClarificationThread) {
  const nick = thread.nickname?.trim();
  const user = thread.username?.trim();
  const studentNo = thread.student_no?.trim();
  const base = nick || user || `用户 #${thread.user_id}`;
  return studentNo ? `${base} (${studentNo})` : base;
}

function threadProblemBadge(thread: EnrichedClarificationThread) {
  if (thread.problem_display_seq != null) {
    return sequenceLabel(thread.problem_display_seq);
  }
  if (thread.problem_id != null) {
    const match = lineupByProblemId.value.get(thread.problem_id);
    if (match) return sequenceLabel(match.seq);
    return `#${thread.problem_id}`;
  }
  return undefined;
}

function threadProblemLabel(thread: EnrichedClarificationThread) {
  if (thread.problem_display_seq != null) {
    const seq = sequenceLabel(thread.problem_display_seq);
    return thread.problem_title ? `${seq}. ${thread.problem_title}` : `题目 ${seq}`;
  }
  if (thread.problem_id != null) {
    const match = lineupByProblemId.value.get(thread.problem_id);
    if (match) return `${sequenceLabel(match.seq)}. ${match.title}`;
    return `题目 #${thread.problem_id}`;
  }
  return undefined;
}

function statusMeta(value: number) {
  return statuses[value] ?? { label: '未知', value, severity: 'secondary' as const };
}

function messageSenderLabel(msg: EnrichedClarificationMessage) {
  const name = msg.sender_nickname?.trim() || msg.sender_username?.trim();
  if (msg.is_from_admin) {
    return name ? `${name}（管理员）` : '管理员';
  }
  if (name) return name;
  if (!isStaff.value) return '我';
  const currentThread = detail.value?.thread;
  if (currentThread && currentThread.user_id === msg.sender_id) {
    return threadAskerLabel(currentThread);
  }
  return `用户 #${msg.sender_id}`;
}

const failedAvatars = ref(new Set<string>());
function resolvedAvatar(raw: string | null | undefined) {
  const url = safeAvatarUrl(raw);
  return url && !failedAvatars.value.has(url) ? url : null;
}
function markAvatarFailed(raw: string | null | undefined) {
  const url = safeAvatarUrl(raw);
  if (!url || failedAvatars.value.has(url)) return;
  const next = new Set(failedAvatars.value);
  next.add(url);
  failedAvatars.value = next;
}

function isOwnMessage(msg: EnrichedClarificationMessage) {
  return isStaff.value ? msg.is_from_admin : !msg.is_from_admin;
}

const totalUnread = computed(() =>
  (threads.value ?? []).reduce((sum, item) => sum + threadUnreadCount(item), 0),
);

const visibleThreads = computed(() => {
  const query = keyword.value.trim().toLocaleLowerCase();
  return (threads.value ?? []).filter((item) => {
    if (unreadOnly.value && threadUnreadCount(item) <= 0) return false;
    if (!query) return true;
    const hay = [
      item.title,
      item.nickname ?? '',
      item.username ?? '',
      item.student_no ?? '',
      threadProblemLabel(item) ?? '',
    ]
      .join(' ')
      .toLocaleLowerCase();
    return hay.includes(query);
  });
});

// In embedded modal mode (e.g., Dashboard), auto-select once on initial load so Back/filter stays user-controlled.
const autoSelected = ref(false);
watch(
  () => contest.id,
  () => {
    autoSelected.value = false;
    failedAvatars.value = new Set();
  },
  { flush: 'sync' },
);
watch(
  [() => mode, visibleThreads],
  ([currentMode, rows]) => {
    if (
      currentMode !== 'embedded' ||
      autoSelected.value ||
      threadId.value !== undefined ||
      !rows.length
    ) {
      return;
    }
    const preferred = rows.find((item) => threadUnreadCount(item) > 0) ?? rows[0];
    if (preferred) {
      autoSelected.value = true;
      selectThread(preferred.id);
    }
  },
  { immediate: true },
);

const messages = computed(() => detail.value?.messages ?? []);
const detailInitialLoading = computed(() => detailLoading.value && !detail.value);
const richComposer = ref(false);
const messageContainer = ref<HTMLElement>();

registerIndexedMarkdownPreview('contest-clarification-message', renderClarificationMarkdown);
const unregisterComposePreview = registerMarkdownPreview(
  'contest-clarification-compose',
  images.render,
);
const unregisterReplyPreview = registerMarkdownPreview(
  'contest-clarification-reply-md',
  images.render,
);
onScopeDispose(() => {
  unregisterComposePreview();
  unregisterReplyPreview();
});

watch(
  () => messages.value.at(-1)?.id,
  async () => {
    await nextTick();
    if (messageContainer.value) {
      messageContainer.value.scrollTop = messageContainer.value.scrollHeight;
    }
  },
);

function formatClock(time: string) {
  const date = new Date(time);
  const today = date.toDateString() === new Date().toDateString();
  const hhmm = date.toLocaleTimeString('zh-CN', {
    hour: '2-digit',
    minute: '2-digit',
    hour12: false,
  });
  return today
    ? hhmm
    : `${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')} ${hhmm}`;
}

function handleReplyKeydown(event: KeyboardEvent) {
  if ((event.ctrlKey || event.metaKey) && event.key === 'Enter') {
    event.preventDefault();
    void send();
  }
}

const composeDialogVisible = computed({
  get: () => creating.value,
  set: (value: boolean) => {
    if (!value) closeCompose();
  },
});

async function submitReply() {
  await send();
}

async function submitCompose() {
  await send();
}
</script>

<template>
  <div
    class="clarification-workspace flex w-full flex-col overflow-hidden rounded-xl border border-surface-200 bg-surface-0 shadow-sm dark:border-surface-800 dark:bg-surface-900"
    :class="mode === 'embedded' ? 'h-[72vh] min-h-[520px]' : 'h-[calc(100vh-16rem)] min-h-[560px]'"
  >
    <!-- Top Toolbar -->
    <div
      class="flex flex-wrap items-center justify-between gap-3 border-b border-surface-200 bg-surface-50/70 px-4 py-3 dark:border-surface-800 dark:bg-surface-800/40"
    >
      <div class="flex min-w-0 items-center gap-2.5">
        <span
          class="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-primary/10 text-primary"
          aria-hidden="true"
        >
          <i class="pi pi-comments text-base" />
        </span>
        <div class="min-w-0">
          <div class="flex flex-wrap items-center gap-2">
            <h2 class="text-base font-semibold text-color">
              {{ isStaff ? '比赛答疑管理' : '答疑解惑' }}
            </h2>
            <Tag v-if="isStaff" value="管理员视图" severity="info" class="!text-xs" />
            <Badge
              v-if="totalUnread > 0"
              :value="`${totalUnread} 未读`"
              severity="warn"
              class="!text-xs"
            />
          </div>
          <p class="mt-0.5 text-xs text-muted-color">
            {{
              isStaff
                ? '实时查看并回复参赛者提问，支持状态标记与赛题筛选'
                : '仅受理题面勘误与赛制疑问，管理员不提供解题思路'
            }}
          </p>
        </div>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <Button
          v-if="isStaff"
          type="button"
          :label="unreadOnly ? '仅看未读' : '全部答疑'"
          :icon="unreadOnly ? 'pi pi-filter-fill' : 'pi pi-filter'"
          :severity="unreadOnly ? 'warn' : 'secondary'"
          :outlined="!unreadOnly"
          size="small"
          @click="unreadOnly = !unreadOnly"
        />
        <Button
          type="button"
          icon="pi pi-refresh"
          label="刷新"
          severity="secondary"
          text
          size="small"
          :loading="listLoading"
          @click="reloadList()"
        />
        <Button
          v-if="canCompose"
          type="button"
          icon="pi pi-plus"
          label="发起提问"
          size="small"
          @click="openCompose"
        />
      </div>
    </div>

    <!-- Split Workspace -->
    <div class="flex min-h-0 flex-1 overflow-hidden">
      <!-- Left Pane: Thread List -->
      <aside
        aria-label="答疑列表"
        class="flex min-h-0 flex-col border-r border-surface-200 bg-surface-0 dark:border-surface-800 dark:bg-surface-900"
        :class="
          threadId !== undefined
            ? 'hidden w-full lg:flex lg:w-[330px] xl:w-[370px] shrink-0'
            : 'flex w-full lg:w-[330px] xl:w-[370px] shrink-0'
        "
      >
        <!-- Filters -->
        <div class="space-y-2 border-b border-surface-200 p-3 dark:border-surface-800">
          <div class="relative">
            <i
              class="pi pi-search pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-xs text-muted-color"
              aria-hidden="true"
            />
            <InputText
              v-model="keyword"
              :placeholder="isStaff ? '搜索标题、提问者或赛题...' : '搜索我的提问...'"
              size="small"
              class="w-full !pl-8"
              aria-label="搜索答疑"
            />
          </div>
          <div class="grid grid-cols-2 gap-2">
            <Select
              :model-value="status"
              :options="statuses"
              option-label="label"
              option-value="value"
              placeholder="全部状态"
              aria-label="状态筛选"
              size="small"
              show-clear
              class="w-full"
              @update:model-value="filter('status', $event)"
            />
            <Select
              :model-value="problemSeq"
              :options="problemOptions"
              option-label="label"
              option-value="seq"
              placeholder="全部赛题"
              aria-label="赛题筛选"
              size="small"
              show-clear
              class="w-full"
              @update:model-value="filter('problem_seq', $event)"
            />
          </div>
        </div>

        <!-- Thread Items -->
        <div class="min-h-0 flex-1 overflow-y-auto p-2">
          <div v-if="listFailure" class="flex flex-col items-center gap-2 py-10 text-center">
            <span class="text-sm text-muted-color">答疑列表加载失败</span>
            <Button label="重试" size="small" severity="secondary" outlined @click="reloadList()" />
          </div>

          <div v-else-if="listLoading && !threads" class="flex items-center justify-center py-12">
            <ProgressSpinner style="width: 32px; height: 32px" stroke-width="5" />
          </div>

          <div
            v-else-if="!visibleThreads.length"
            class="flex flex-col items-center justify-center gap-2 py-14 text-center text-muted-color"
          >
            <i class="pi pi-inbox text-2xl opacity-45" aria-hidden="true" />
            <p class="text-sm font-medium text-color">
              {{ unreadOnly ? '暂无未读答疑' : '暂无符合条件的答疑' }}
            </p>
            <p v-if="canCompose && !unreadOnly" class="text-xs">
              如对题面或样例有疑问，可点击上方“发起提问”
            </p>
          </div>

          <ul v-else class="space-y-1.5">
            <li v-for="item in visibleThreads" :key="item.id">
              <button
                type="button"
                class="group w-full rounded-xl border p-3 text-left transition-all"
                :class="
                  threadId === item.id
                    ? 'border-primary/40 bg-primary/5 shadow-sm dark:border-primary/50 dark:bg-primary/10'
                    : 'border-transparent bg-surface-50/60 hover:border-surface-200 hover:bg-surface-50 dark:bg-surface-800/35 dark:hover:border-surface-700 dark:hover:bg-surface-800/70'
                "
                @click="selectThread(item.id)"
              >
                <div class="flex items-start justify-between gap-2">
                  <div class="min-w-0 flex-1">
                    <div class="flex items-center gap-1.5">
                      <Tag
                        v-if="threadProblemBadge(item)"
                        :value="threadProblemBadge(item)"
                        severity="contrast"
                        class="shrink-0 !px-1.5 !py-0.5 !font-mono !text-[11px]"
                      />
                      <span class="truncate text-sm font-semibold text-color">
                        {{ item.title }}
                      </span>
                    </div>
                  </div>
                  <Badge
                    v-if="threadUnreadCount(item) > 0"
                    :value="threadUnreadCount(item)"
                    severity="warn"
                    class="shrink-0"
                  />
                </div>

                <div class="mt-2 flex flex-wrap items-center justify-between gap-2 text-xs">
                  <div class="flex min-w-0 items-center gap-1.5">
                    <Tag
                      :value="statusMeta(item.status).label"
                      :severity="statusMeta(item.status).severity"
                      class="!px-1.5 !py-0.5 !text-[11px]"
                    />
                    <span
                      v-if="isStaff"
                      class="inline-flex min-w-0 items-center gap-1.5 text-muted-color"
                    >
                      <img
                        v-if="resolvedAvatar(item.avatar_url)"
                        :src="resolvedAvatar(item.avatar_url)!"
                        alt=""
                        class="h-4 w-4 shrink-0 rounded-full object-cover"
                        @error="markAvatarFailed(item.avatar_url)"
                      />
                      <span class="truncate">{{ threadAskerLabel(item) }}</span>
                    </span>
                  </div>
                  <time
                    :datetime="item.last_message_at"
                    class="shrink-0 text-[11px] text-muted-color tabular-nums"
                  >
                    {{ formatClock(item.last_message_at) }}
                  </time>
                </div>
              </button>
            </li>
          </ul>
        </div>
      </aside>

      <!-- Right Pane: Conversation View -->
      <section
        aria-label="答疑对话详情"
        class="flex min-h-0 min-w-0 flex-1 flex-col bg-surface-50/40 dark:bg-surface-950/30"
        :class="threadId === undefined ? 'hidden lg:flex' : 'flex'"
      >
        <div
          v-if="threadId === undefined"
          class="flex flex-1 flex-col items-center justify-center gap-3 p-8 text-center text-muted-color"
        >
          <span
            class="flex h-14 w-14 items-center justify-center rounded-2xl bg-surface-100 text-muted-color dark:bg-surface-800"
            aria-hidden="true"
          >
            <i class="pi pi-comments text-2xl opacity-60" />
          </span>
          <div>
            <p class="text-sm font-semibold text-color">选择一条答疑开始查看</p>
            <p class="mt-1 text-xs text-muted-color">
              {{
                isStaff
                  ? '点击左侧任一参赛者提问，即可在此查看上下文并直接回复'
                  : '在左侧查看历史提问，或点击右上角“发起提问”向管理员咨询'
              }}
            </p>
          </div>
          <Button
            v-if="canCompose"
            type="button"
            icon="pi pi-plus"
            label="发起新提问"
            size="small"
            outlined
            @click="openCompose"
          />
        </div>

        <template v-else>
          <!-- Conversation Header -->
          <div
            class="flex flex-wrap items-center justify-between gap-3 border-b border-surface-200 bg-surface-0 px-4 py-3 dark:border-surface-800 dark:bg-surface-900"
          >
            <div class="flex min-w-0 flex-1 items-start gap-2">
              <Button
                type="button"
                icon="pi pi-arrow-left"
                severity="secondary"
                text
                rounded
                size="small"
                class="lg:!hidden shrink-0"
                aria-label="返回答疑列表"
                @click="selectThread(undefined)"
              />
              <div class="min-w-0 flex-1">
                <div class="flex flex-wrap items-center gap-2">
                  <h3 class="truncate text-base font-semibold text-color">
                    {{ detail?.thread.title ?? '加载中...' }}
                  </h3>
                  <Tag
                    v-if="detail"
                    :value="statusMeta(detail.thread.status).label"
                    :severity="statusMeta(detail.thread.status).severity"
                    class="!text-xs"
                  />
                  <Tag
                    v-if="detail && threadProblemLabel(detail.thread)"
                    :value="threadProblemLabel(detail.thread)"
                    severity="info"
                    class="!text-xs"
                  />
                </div>
                <div
                  v-if="detail"
                  class="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-color"
                >
                  <span v-if="isStaff" class="inline-flex items-center gap-1">
                    <i class="pi pi-user text-[11px]" aria-hidden="true" />
                    提问者：{{ threadAskerLabel(detail.thread) }}
                  </span>
                  <span class="tabular-nums">
                    创建于 {{ formatDate(detail.thread.created_at) }}
                  </span>
                  <span class="tabular-nums">{{ messages.length }} 条消息</span>
                </div>
              </div>
            </div>

            <!-- Admin Status Controls -->
            <div
              v-if="canChangeStatus && detail"
              class="flex shrink-0 flex-wrap items-center gap-1.5"
            >
              <Button
                v-if="detail.thread.status !== 2"
                type="button"
                label="关闭答疑"
                icon="pi pi-lock"
                severity="secondary"
                outlined
                size="small"
                :loading="updatingStatus"
                @click="updateStatus(2)"
              />
              <Button
                v-else
                type="button"
                label="重新打开"
                icon="pi pi-lock-open"
                severity="info"
                outlined
                size="small"
                :loading="updatingStatus"
                @click="updateStatus(0)"
              />
            </div>
          </div>

          <!-- Message Stream -->
          <div ref="messageContainer" class="min-h-0 flex-1 space-y-4 overflow-y-auto px-4 py-4">
            <div v-if="detailInitialLoading" class="flex items-center justify-center py-12">
              <ProgressSpinner style="width: 36px; height: 36px" stroke-width="5" />
            </div>

            <div
              v-else-if="detailFailure || !detail"
              class="flex flex-col items-center justify-center gap-2 py-12 text-center"
            >
              <p class="text-sm text-muted-color">无法加载该答疑会话</p>
              <Button
                v-if="detailFailure && ![401, 403, 404].includes(detailFailure.status ?? 0)"
                label="重试"
                size="small"
                severity="secondary"
                outlined
                @click="reloadDetail()"
              />
            </div>

            <template v-else>
              <div
                v-for="msg in messages"
                :key="msg.id"
                class="flex w-full gap-2.5"
                :class="isOwnMessage(msg) ? 'justify-end' : 'justify-start'"
              >
                <div
                  v-if="!isOwnMessage(msg)"
                  class="mt-5 flex h-8 w-8 shrink-0 items-center justify-center overflow-hidden rounded-full text-xs font-semibold"
                  :class="
                    msg.is_from_admin
                      ? 'bg-emerald-500/15 text-emerald-700 dark:text-emerald-300'
                      : 'bg-surface-200 text-color dark:bg-surface-700'
                  "
                  aria-hidden="true"
                >
                  <img
                    v-if="resolvedAvatar(msg.sender_avatar_url)"
                    :src="resolvedAvatar(msg.sender_avatar_url)!"
                    alt=""
                    class="h-full w-full object-cover"
                    @error="markAvatarFailed(msg.sender_avatar_url)"
                  />
                  <i v-else :class="msg.is_from_admin ? 'pi pi-shield' : 'pi pi-user'" />
                </div>

                <div
                  class="flex max-w-[84%] flex-col md:max-w-[76%]"
                  :class="isOwnMessage(msg) ? 'items-end' : 'items-start'"
                >
                  <div
                    class="mb-1 flex items-center gap-2 px-1 text-xs text-muted-color"
                    :class="isOwnMessage(msg) ? 'flex-row-reverse' : 'flex-row'"
                  >
                    <span class="font-medium text-color">{{ messageSenderLabel(msg) }}</span>
                    <time :datetime="msg.created_at" class="tabular-nums">
                      {{ formatClock(msg.created_at) }}
                    </time>
                  </div>

                  <div
                    class="w-full overflow-hidden rounded-2xl border px-3.5 py-2 shadow-sm"
                    :class="
                      isOwnMessage(msg)
                        ? 'rounded-tr-sm border-blue-200/90 bg-blue-50/90 dark:border-blue-800/80 dark:bg-blue-950/40'
                        : 'rounded-tl-sm border-surface-200 bg-surface-0 dark:border-surface-700 dark:bg-surface-800/80'
                    "
                  >
                    <MdPreview
                      :id="`contest-clarification-message-${msg.id}`"
                      no-mermaid
                      no-katex
                      no-highlight
                      :modelValue="msg.content"
                      :theme="layoutConfig.darkTheme ? 'dark' : 'light'"
                      class="!bg-transparent !p-0"
                    />
                  </div>
                </div>

                <div
                  v-if="isOwnMessage(msg)"
                  class="mt-5 flex h-8 w-8 shrink-0 items-center justify-center overflow-hidden rounded-full bg-blue-500/15 text-xs font-semibold text-blue-600 dark:text-blue-300"
                  aria-hidden="true"
                >
                  <img
                    v-if="resolvedAvatar(msg.sender_avatar_url)"
                    :src="resolvedAvatar(msg.sender_avatar_url)!"
                    alt=""
                    class="h-full w-full object-cover"
                    @error="markAvatarFailed(msg.sender_avatar_url)"
                  />
                  <i v-else :class="msg.is_from_admin ? 'pi pi-shield' : 'pi pi-user'" />
                </div>
              </div>
            </template>
          </div>

          <!-- Reply Composer -->
          <div
            v-if="detail"
            class="border-t border-surface-200 bg-surface-0 p-3 dark:border-surface-800 dark:bg-surface-900"
          >
            <div
              v-if="!canReply"
              class="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-dashed border-surface-200 bg-surface-50 px-3.5 py-2.5 text-xs text-muted-color dark:border-surface-700 dark:bg-surface-800/50"
            >
              <span>
                {{
                  detail.thread.status === 2
                    ? '该答疑已关闭，暂时不可继续回复。'
                    : '比赛未处于进行中，参赛者当前无法继续回复。'
                }}
              </span>
              <Button
                v-if="canChangeStatus && detail.thread.status === 2"
                type="button"
                label="重新打开并回复"
                size="small"
                severity="info"
                text
                :loading="updatingStatus"
                @click="updateStatus(0)"
              />
            </div>

            <form v-else class="flex flex-col gap-2.5" @submit.prevent="submitReply">
              <div
                v-if="richComposer"
                class="overflow-hidden rounded-xl border border-surface-200 dark:border-surface-700"
              >
                <MdEditor
                  id="contest-clarification-reply-md"
                  v-model="content"
                  no-mermaid
                  no-katex
                  no-highlight
                  :disabled="sending"
                  :theme="layoutConfig.darkTheme ? 'dark' : 'light'"
                  :toolbars-exclude="['save', 'github', 'mermaid', 'katex']"
                  class="!h-[180px] !border-none"
                  :placeholder="
                    isStaff
                      ? '输入管理员回复（支持 Markdown 与图片）...'
                      : '输入追问内容（支持 Markdown 与图片）...'
                  "
                  @on-upload-img="images.stage"
                />
              </div>
              <Textarea
                v-else
                v-model="content"
                rows="3"
                auto-resize
                class="max-h-40 w-full"
                :placeholder="
                  isStaff
                    ? '输入管理员回复（支持 Markdown，Ctrl+Enter 发送）...'
                    : '输入追问内容（支持 Markdown，Ctrl+Enter 发送）...'
                "
                :disabled="sending"
                @keydown="handleReplyKeydown"
              />

              <div class="flex flex-wrap items-center justify-between gap-2">
                <Button
                  type="button"
                  :label="richComposer ? '切换简洁输入' : 'Markdown 编辑器'"
                  :icon="richComposer ? 'pi pi-align-left' : 'pi pi-file-edit'"
                  severity="secondary"
                  text
                  size="small"
                  :disabled="sending"
                  @click="richComposer = !richComposer"
                />
                <Button
                  type="submit"
                  :label="sending ? '发送中' : isStaff ? '发送回复' : '发送消息'"
                  icon="pi pi-send"
                  size="small"
                  :loading="sending"
                  :disabled="!content.trim() || sending"
                />
              </div>
            </form>
          </div>
        </template>
      </section>
    </div>

    <!-- Participant New Question Dialog -->
    <Dialog
      v-model:visible="composeDialogVisible"
      header="发起比赛答疑"
      modal
      :closable="!sending"
      :close-on-escape="!sending"
      :draggable="false"
      :style="{ width: '44rem', maxWidth: '94vw' }"
      :close-button-props="{ 'aria-label': '关闭' }"
    >
      <form class="flex flex-col gap-4" @submit.prevent="submitCompose">
        <p
          class="rounded-lg border border-blue-200/80 bg-blue-50/70 px-3 py-2 text-xs text-blue-800 dark:border-blue-900 dark:bg-blue-950/40 dark:text-blue-200"
        >
          管理员无法提供解题思路或判题结果；若发现题面排版错误、描述歧义或数据问题，请清晰说明。
        </p>

        <div class="grid gap-3 sm:grid-cols-3">
          <div class="flex flex-col gap-1.5 sm:col-span-2">
            <label for="clarification-title" class="text-sm font-medium text-color">
              <span class="text-red-500">*</span> 问题标题
            </label>
            <InputText
              id="clarification-title"
              v-model="title"
              maxlength="128"
              placeholder="简要描述您的问题"
              class="w-full"
              :disabled="sending"
              required
            />
          </div>
          <div class="flex flex-col gap-1.5">
            <label class="text-sm font-medium text-color">关联赛题（可选）</label>
            <Select
              v-model="problem"
              :options="problemOptions"
              option-label="label"
              option-value="seq"
              placeholder="不限定题目"
              aria-label="关联赛题"
              show-clear
              :disabled="sending"
              class="w-full"
            />
          </div>
        </div>

        <div class="flex flex-col gap-1.5">
          <label class="text-sm font-medium text-color">
            <span class="text-red-500">*</span> 详细描述（支持 Markdown）
          </label>
          <div class="overflow-hidden rounded-xl border border-surface-200 dark:border-surface-700">
            <MdEditor
              id="contest-clarification-compose"
              v-model="content"
              no-mermaid
              no-katex
              no-highlight
              :disabled="sending"
              :theme="layoutConfig.darkTheme ? 'dark' : 'light'"
              :toolbars-exclude="['save', 'github', 'mermaid', 'katex']"
              class="!h-[220px] !border-none"
              placeholder="请清晰描述您的疑问（支持 Markdown 与图片）..."
              @on-upload-img="images.stage"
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
            :disabled="sending"
            @click="closeCompose"
          />
          <Button
            type="submit"
            label="提交问题"
            icon="pi pi-send"
            :loading="sending"
            :disabled="!title.trim() || !content.trim() || sending"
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
  font-size: 0.875rem;
  line-height: 1.6;
  color: inherit;
}
</style>
