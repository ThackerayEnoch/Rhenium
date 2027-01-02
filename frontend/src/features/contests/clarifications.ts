import { isAuthHandled } from '@/api/errors';
import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, onScopeDispose, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { useAuthSession } from '@/features/auth/injection';
import { positiveId } from '@/features/submissions/progress';
import {
  createClarification,
  getClarification,
  getLineup,
  listClarifications,
  replyClarification,
  setClarificationStatus,
  uploadClarificationImage,
  type ClarificationDetail,
  type ClarificationMessage,
  type ClarificationThread,
  type Contest,
} from './api';
import { isContestImage, renderClarificationMarkdown } from './markdown';
import { contestError, sequence, useContestResource } from './resource';

export type EnrichedClarificationThread = ClarificationThread;
export type EnrichedClarificationMessage = ClarificationMessage;
export type EnrichedClarificationDetail = ClarificationDetail;

export interface UseClarificationsOptions {
  mode?: 'route' | 'embedded';
  onActivity?: () => void;
}

export function useClarifications(contest: () => Contest, options: UseClarificationsOptions = {}) {
  const mode = options.mode ?? 'route';
  const client = useApiClient();
  const route = useRoute();
  const router = useRouter();
  const auth = useAuthSession();
  const notify = useNotify();
  const account = computed(() => auth.state.user?.id);

  const isStaff = computed(() => contest().can_manage === true);
  const canChangeStatus = computed(() => {
    if (!isStaff.value) return false;
    const perms = auth.state.user?.perms ?? [];
    return perms.includes('contest:update') || perms.includes('contest:update:all');
  });

  const localThreadId = ref<number>();
  const localCreating = ref(false);
  const localStatus = ref<number>();
  const localProblemSeq = ref<number>();
  const unreadOnly = ref(false);
  const keyword = ref('');

  const threadId = computed(() =>
    mode === 'route' ? positiveId(route.params.threadId) : localThreadId.value,
  );
  const creating = computed(() =>
    mode === 'route' ? !threadId.value && route.query.compose === '1' : localCreating.value,
  );
  const status = computed(() =>
    mode === 'route' ? sequence(route.query.status) : localStatus.value,
  );
  const problemSeq = computed(() =>
    mode === 'route' ? sequence(route.query.problem_seq) : localProblemSeq.value,
  );

  const title = ref('');
  const content = ref('');
  const problem = ref<number>();
  const sending = ref(false);
  const sendError = ref('');
  const updatingStatus = ref(false);

  const canLoad = computed(() =>
    Boolean(account.value && (isStaff.value || contest().is_registered)),
  );

  const visibilityOptions = { pauseWhenHidden: true, foregroundMinGapMs: 3000 } as const;

  const list = useContestResource<EnrichedClarificationThread[]>(
    computed(() =>
      canLoad.value
        ? `${contest().id}/${isStaff.value ? 'staff' : 'user'}/${status.value}/${problemSeq.value}`
        : undefined,
    ),
    async () => {
      const id = contest().id;
      const user = account.value;
      if (!user || (!isStaff.value && !contest().is_registered)) return undefined;
      const rows = await listClarifications(
        id,
        {
          status: status.value,
          problem_seq: problemSeq.value,
        },
        client,
      );
      if (isStaff.value) return rows.filter((row) => row.contest_id === id);
      return rows.filter((row) => row.user_id === user && row.contest_id === id);
    },
    15000,
    visibilityOptions,
  );

  let notifiedDetailKey: string | undefined;
  let lastDetailSignature: string | undefined;

  const detail = useContestResource<EnrichedClarificationDetail>(
    computed(() =>
      canLoad.value && threadId.value !== undefined
        ? `${contest().id}/${isStaff.value ? 'staff' : 'user'}/${threadId.value}`
        : undefined,
    ),
    async () => {
      const contestId = contest().id;
      const id = threadId.value;
      const user = account.value;
      const staff = isStaff.value;
      if (!id || !user || (!staff && !contest().is_registered)) return undefined;
      const detailKey = `${contestId}:${staff ? 'staff' : 'user'}:${id}`;
      const result = await getClarification(contestId, id, client);
      if (disposed || account.value !== user || contest().id !== contestId) return undefined;
      if (!staff && result.thread.user_id !== user) return undefined;
      // Opening a thread marks unread messages as read on the backend; sync local list unread count.
      let hadUnread = false;
      const rows = list.data.value;
      if (rows) {
        const idx = rows.findIndex((row) => row.id === id);
        const target = idx >= 0 ? rows[idx] : undefined;
        hadUnread = target
          ? staff
            ? target.admin_unread_count > 0
            : target.user_unread_count > 0
          : false;
        if (target && hadUnread) {
          const updated = [...rows];
          updated[idx] = {
            ...target,
            admin_unread_count: result.thread.admin_unread_count,
            user_unread_count: result.thread.user_unread_count,
          };
          list.data.value = updated;
        }
      }
      const detailSignature = `${result.messages.length}:${result.messages.at(-1)?.id ?? ''}:${result.thread.last_message_at}`;
      const sameThreadStillActive =
        threadId.value === id &&
        `${contest().id}:${isStaff.value ? 'staff' : 'user'}:${id}` === detailKey;
      const isFirstReadForThread = notifiedDetailKey !== detailKey;
      const detailChanged = !isFirstReadForThread && lastDetailSignature !== detailSignature;
      if (sameThreadStillActive) {
        notifiedDetailKey = detailKey;
        lastDetailSignature = detailSignature;
      }
      if (isFirstReadForThread || hadUnread || detailChanged) {
        options.onActivity?.();
      }
      return result;
    },
    10000,
    visibilityOptions,
  );

  const lineup = useContestResource(
    computed(() => contest().id),
    () => getLineup(contest().id, client),
  );

  const canCompose = computed(
    () => !isStaff.value && contest().is_registered && contest().phase === 'running',
  );
  const canReply = computed(() => {
    const current = detail.data.value;
    if (!current || current.thread.status === 2) return false;
    if (isStaff.value) return true;
    return canCompose.value;
  });

  const listTarget = computed(() => ({
    name: 'Clarifications',
    params: { contestId: contest().id },
    query: { status: status.value, problem_seq: problemSeq.value },
  }));

  function selectThread(id: number | undefined) {
    if (mode === 'route') {
      if (id === undefined) {
        void router.push(listTarget.value);
      } else {
        void router.push({
          name: 'Clarification',
          params: { contestId: contest().id, threadId: id },
          query: listTarget.value.query,
        });
      }
    } else {
      localCreating.value = false;
      localThreadId.value = id;
    }
  }

  function openCompose() {
    if (!canCompose.value) return;
    if (mode === 'route') {
      void router.push({ ...listTarget.value, query: { ...listTarget.value.query, compose: '1' } });
    } else {
      localCreating.value = true;
    }
  }

  function closeCompose() {
    if (sending.value) return;
    if (mode === 'route') {
      void router.push(listTarget.value);
    } else {
      localCreating.value = false;
    }
  }

  function filter(key: 'status' | 'problem_seq', value: number | null | undefined) {
    const next = value ?? undefined;
    if (mode === 'route') {
      void router.push({
        ...listTarget.value,
        query: { ...listTarget.value.query, [key]: next },
      });
    } else if (key === 'status') {
      localStatus.value = next;
    } else {
      localProblemSeq.value = next;
    }
  }

  let revision = 0;
  let disposed = false;
  const stagedImages = new Map<string, File>();

  function clearImages(preserveContent?: string) {
    for (const url of stagedImages.keys()) {
      if (preserveContent && preserveContent.includes(url)) continue;
      URL.revokeObjectURL(url);
      stagedImages.delete(url);
    }
  }

  function hasUnconvertedLocalImage(text: string): boolean {
    for (const url of stagedImages.keys()) {
      if (text.includes(url)) return true;
    }
    return /!\[[^\]]*\]\(\s*blob:/i.test(text);
  }

  function stageImages(filesToStage: File[], callback: (urls: string[]) => void) {
    if (sending.value) {
      callback([]);
      return;
    }
    const urls: string[] = [];
    for (const file of filesToStage) {
      if (!file.name.trim() || !/^image\/(?:jpeg|png|gif|webp)$/.test(file.type)) {
        notify.error('请选择 JPG、PNG、GIF 或 WebP 图片。');
        continue;
      }
      const url = URL.createObjectURL(file);
      stagedImages.set(url, file);
      urls.push(url);
    }
    callback(urls);
  }

  async function uploadStagedImages(
    contestId: number,
    draft: { value: string },
    request: number,
  ): Promise<boolean> {
    const pending = [...stagedImages].filter(([url]) => draft.value.includes(url));
    for (const [url, file] of pending) {
      if (!draft.value.includes(url)) continue;
      const uploaded = await uploadClarificationImage(contestId, file, client);
      if (disposed || request !== revision) return false;
      if (!isContestImage(uploaded.url)) {
        throw new Error('Unexpected clarification image URL');
      }
      draft.value = draft.value.replaceAll(url, uploaded.url);
      content.value = content.value.replaceAll(url, uploaded.url);
      URL.revokeObjectURL(url);
      stagedImages.delete(url);
    }
    return true;
  }

  const images = {
    stage: stageImages,
    clear: clearImages,
    render: (source: string) => renderClarificationMarkdown(source, (url) => stagedImages.has(url)),
  };

  function resetComposer() {
    revision += 1;
    clearImages();
    title.value = '';
    content.value = '';
    problem.value = undefined;
    sending.value = false;
    updatingStatus.value = false;
    sendError.value = '';
  }

  watch(
    [() => contest().id, isStaff, account, threadId],
    () => {
      notifiedDetailKey = undefined;
      lastDetailSignature = undefined;
    },
    { flush: 'sync' },
  );
  watch([account, threadId, creating], resetComposer, { flush: 'sync' });
  watch(
    () => contest().id,
    () => {
      if (mode === 'embedded') {
        localThreadId.value = undefined;
        localCreating.value = false;
        localStatus.value = undefined;
        localProblemSeq.value = undefined;
        unreadOnly.value = false;
        keyword.value = '';
      }
    },
    { flush: 'sync' },
  );
  onScopeDispose(() => {
    disposed = true;
    resetComposer();
  });

  async function send() {
    if (sending.value || !account.value || !content.value.trim()) return false;
    const id = contest().id;
    const existing = threadId.value;
    if (creating.value ? !canCompose.value || !title.value.trim() : !existing || !canReply.value) {
      return false;
    }
    const request = revision;
    const isCreating = creating.value;
    const snapshotTitle = title.value.trim();
    const snapshotProblem = problem.value;
    const draft = { value: content.value };
    sending.value = true;
    sendError.value = '';
    try {
      if (!(await uploadStagedImages(id, draft, request))) return false;
      const draftMutated =
        content.value !== draft.value ||
        (isCreating && (title.value.trim() !== snapshotTitle || problem.value !== snapshotProblem));
      if (draftMutated || hasUnconvertedLocalImage(draft.value)) {
        notify.warn('草稿在上传期间已更新或包含未转换的图片，请再次点击发送。');
        return false;
      }
      if (existing && !isCreating) {
        const message = await replyClarification(id, existing, draft.value, client);
        if (disposed || request !== revision) return false;
        const current = detail.data.value;
        if (current && !current.messages.some(({ id: messageId }) => messageId === message.id)) {
          detail.data.value = {
            ...current,
            thread: {
              ...current.thread,
              status: isStaff.value ? 1 : 0,
              admin_unread_count: isStaff.value ? 0 : current.thread.admin_unread_count + 1,
              user_unread_count: isStaff.value ? current.thread.user_unread_count + 1 : 0,
              last_message_at: message.created_at,
            },
            messages: [...current.messages, message],
          };
          const detailKey = `${id}:${isStaff.value ? 'staff' : 'user'}:${existing}`;
          notifiedDetailKey = detailKey;
          lastDetailSignature = `${detail.data.value.messages.length}:${message.id}:${message.created_at}`;
        }
        if (content.value === draft.value) {
          content.value = '';
          clearImages();
        } else {
          clearImages(content.value);
        }
        await detail.reload();
        if (disposed || request !== revision) return false;
        if (account.value) void list.reload();
        options.onActivity?.();
        return true;
      } else {
        const result = await createClarification(
          id,
          {
            title: snapshotTitle,
            content: draft.value,
            problem_seq: snapshotProblem,
          },
          client,
        );
        if (disposed || request !== revision) return false;
        if (title.value.trim() === snapshotTitle) title.value = '';
        if (problem.value === snapshotProblem) problem.value = undefined;
        if (content.value === draft.value) {
          content.value = '';
          clearImages();
        } else {
          clearImages(content.value);
        }
        if (mode === 'route') {
          await router.replace({
            name: 'Clarification',
            params: { contestId: id, threadId: result.thread.id },
            query: listTarget.value.query,
          });
          if (disposed) return false;
        } else {
          localCreating.value = false;
          localThreadId.value = result.thread.id;
        }
        if (account.value) void list.reload();
        options.onActivity?.();
        return true;
      }
    } catch (reason) {
      if (disposed || isAuthHandled(reason)) return false;
      if (request === revision) {
        sendError.value = contestError(reason);
        notify.error(sendError.value);
      }
      return false;
    } finally {
      if (!disposed && request === revision) sending.value = false;
    }
  }

  async function updateStatus(nextStatus: number) {
    const id = threadId.value;
    if (!id || !canChangeStatus.value || updatingStatus.value) return;
    if (detail.data.value?.thread.status === nextStatus) return;
    const request = revision;
    updatingStatus.value = true;
    try {
      await setClarificationStatus(contest().id, id, nextStatus, client);
      if (disposed || request !== revision) return;
      if (detail.data.value && detail.data.value.thread.id === id) {
        detail.data.value = {
          ...detail.data.value,
          thread: { ...detail.data.value.thread, status: nextStatus },
        };
      }
      const rows = list.data.value;
      if (rows) {
        list.data.value = rows.map((row) => (row.id === id ? { ...row, status: nextStatus } : row));
      }
      const label = nextStatus === 2 ? '已关闭' : nextStatus === 1 ? '已回复' : '待回复';
      notify.success(`答疑状态已更新为「${label}」。`);
      void list.reload();
      options.onActivity?.();
    } catch (reason) {
      if (!disposed && request === revision && !isAuthHandled(reason)) {
        notify.error(contestError(reason));
      }
    } finally {
      if (!disposed && request === revision) updatingStatus.value = false;
    }
  }

  return {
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
    sendError,
    updatingStatus,
    list,
    detail,
    lineup,
    canCompose,
    canReply,
    listTarget,
    images,
    selectThread,
    openCompose,
    closeCompose,
    filter,
    send,
    updateStatus,
  };
}
