import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, onScopeDispose, ref, shallowRef, watch } from 'vue';
import { useRoute } from 'vue-router';
import { ApiError, isAuthHandled } from '@/api/errors';
import { useAuthSession } from '@/features/auth/injection';
import { useFeaturePolicy } from '@/features/policy/queries';
import { getPublicProfile, safeAvatarUrl } from '@/features/portal/api';
import {
  commentOnIssue,
  deleteIssue,
  deleteIssueComment,
  getIssue,
  issueError,
  updateIssue,
} from './api';
import type { IssueDetail, IssueUpdate } from './api';
import { useIssueImages } from './images';

export function useIssueDetail() {
  const client = useApiClient();
  const route = useRoute();
  const auth = useAuthSession();
  const featurePolicy = useFeaturePolicy();
  const user = computed(() => (auth.state.status === 'authenticated' ? auth.state.user : null));
  const id = computed(() => {
    const raw = route.params.issueId;
    const value = Number(raw);
    return typeof raw === 'string' && /^\d+$/.test(raw) && Number.isSafeInteger(value) && value > 0
      ? value
      : undefined;
  });
  const issue = shallowRef<IssueDetail>();
  const authors = shallowRef(new Map<number, string>());
  const authorAvatars = shallowRef(new Map<number, string | null>());
  const currentUserAvatar = computed(() => {
    const account = user.value;
    const direct = safeAvatarUrl(account && 'avatar_url' in account ? account.avatar_url : null);
    if (direct) return direct;
    return account ? (authorAvatars.value.get(account.id) ?? null) : null;
  });
  const loading = ref(false);
  const failure = ref<'missing' | 'network'>();
  const busy = ref(false);
  const error = ref('');
  const notify = useNotify();
  const newComment = ref('');
  const images = useIssueImages();
  const manage = computed(() =>
    Boolean(
      user.value?.perms.includes('issue:manage') ||
      user.value?.roles.some((role) =>
        typeof role === 'string' ? role === 'sysadmin' : role.code === 'sysadmin',
      ),
    ),
  );
  const closed = computed(() => issue.value?.status === 4);
  const ownsOpenIssue = computed(() =>
    Boolean(user.value && issue.value && user.value.id === issue.value.user_id && !closed.value),
  );
  const feedbackStatus = featurePolicy.state('allow_issue_feedback');
  const canEdit = computed(() =>
    Boolean(
      issue.value && (manage.value || (ownsOpenIssue.value && feedbackStatus.value === 'open')),
    ),
  );
  const canComment = computed(() =>
    Boolean(
      user.value &&
      issue.value &&
      (manage.value || (!closed.value && feedbackStatus.value === 'open')),
    ),
  );

  let scope = 0;

  async function load() {
    const issueId = id.value;
    const current = scope;
    if (issueId === undefined) {
      failure.value = 'missing';
      notify.error('反馈不存在。');
      return;
    }
    loading.value = true;
    failure.value = undefined;
    try {
      const detail = await getIssue(issueId, client);
      if (current === scope) issue.value = detail;
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      if (current !== scope) return;
      issue.value = undefined;
      failure.value = reason instanceof ApiError && reason.status === 404 ? 'missing' : 'network';
      notify.error(issueError(reason, '无法读取反馈，请重试。'));
    } finally {
      if (current === scope) loading.value = false;
    }
  }

  watch(
    [id, () => user.value?.id, () => auth.state.status, () => user.value?.perms],
    () => {
      scope += 1;
      issue.value = undefined;
      authors.value = new Map();
      authorAvatars.value = new Map();
      loading.value = false;
      busy.value = false;
      error.value = '';
      newComment.value = '';
      images.clear();
      void load();
    },
    { immediate: true, flush: 'sync' },
  );
  onScopeDispose(() => {
    scope += 1;
  });

  watch(
    () => [issue.value?.user_id, issue.value?.comments, user.value?.id] as const,
    async ([issueAuthorId, comments, currentId], _, onCleanup) => {
      let active = true;
      onCleanup(() => {
        active = false;
      });
      const ids = new Set<number>();
      if (issueAuthorId !== undefined) ids.add(issueAuthorId);
      if (comments) {
        for (const { user_id } of comments) ids.add(user_id);
      }
      if (
        currentId !== undefined &&
        !safeAvatarUrl(user.value && 'avatar_url' in user.value ? user.value.avatar_url : null)
      ) {
        ids.add(currentId);
      }
      for (const userId of ids) {
        if (authors.value.has(userId) && authorAvatars.value.has(userId)) continue;
        let nickname = '';
        let avatarUrl: string | null = null;
        try {
          const profile = await getPublicProfile(userId, client);
          nickname = profile.nickname || '';
          avatarUrl = safeAvatarUrl(profile.avatar_url);
        } catch {
          // The public profile may no longer be available.
        }
        if (!active) return;
        authors.value = new Map(authors.value).set(userId, nickname);
        authorAvatars.value = new Map(authorAvatars.value).set(userId, avatarUrl);
      }
    },
    { flush: 'sync' },
  );

  async function run(
    action: (issueId: number, isCurrent: () => boolean) => Promise<boolean>,
    fallback: string,
  ) {
    const issueId = id.value;
    if (issueId === undefined || busy.value || !issue.value) return false;
    const current = scope;
    const isCurrent = () => current === scope;
    busy.value = true;
    error.value = '';
    try {
      return (await action(issueId, isCurrent)) && isCurrent();
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      if (
        reason instanceof ApiError &&
        reason.status === 403 &&
        reason.code === 'FEATURE_DISABLED'
      ) {
        void featurePolicy.reject('allow_issue_feedback');
      }
      if (isCurrent()) {
        error.value = issueError(reason, fallback);
        notify.error(error.value);
      }
      return false;
    } finally {
      if (isCurrent()) busy.value = false;
    }
  }

  function update(body: IssueUpdate) {
    if (!canEdit.value) {
      if (!manage.value && feedbackStatus.value !== 'open') {
        error.value =
          feedbackStatus.value === 'failed'
            ? '暂时无法读取反馈设置，请重试。'
            : '当前暂不允许修改问题反馈。';
        notify.error(error.value);
      }
      return Promise.resolve(false);
    }
    return run(async (issueId, isCurrent) => {
      const updated = await updateIssue(issueId, body, client);
      if (isCurrent() && issue.value) issue.value = { ...updated, comments: issue.value.comments };
      return true;
    }, '无法更新反馈，请检查输入并重试。');
  }

  function remove() {
    if (!manage.value) return Promise.resolve(false);
    return run(async (issueId) => {
      await deleteIssue(issueId, client);
      return true;
    }, '删除反馈失败，请重试。');
  }

  function removeComment(commentId: number) {
    if (!manage.value) return Promise.resolve(false);
    return run(async (issueId, isCurrent) => {
      await deleteIssueComment(issueId, commentId, client);
      if (isCurrent() && issue.value) {
        const comments = issue.value.comments.filter(({ id }) => id !== commentId);
        issue.value = { ...issue.value, comments, comment_count: comments.length };
      }
      return true;
    }, '删除评论失败，请重试。');
  }

  function submitComment() {
    if (!canComment.value || !newComment.value.trim()) {
      if (user.value && !manage.value && feedbackStatus.value !== 'open') {
        error.value =
          feedbackStatus.value === 'failed'
            ? '暂时无法读取反馈设置，请重试。'
            : '当前暂不允许提交问题反馈。';
        notify.error(error.value);
      }
      return Promise.resolve(false);
    }
    return run(async (issueId, isCurrent) => {
      if ([...newComment.value.trim()].length > 10_000 || newComment.value.includes('\0')) {
        error.value = '评论最多 10,000 个字符，且须符合反馈格式。';
        notify.error(error.value);
        return false;
      }
      if (images.hasPending(newComment.value) && feedbackStatus.value !== 'open') {
        error.value = '当前暂不允许上传问题反馈图片。';
        notify.error(error.value);
        return false;
      }
      if (!(await images.upload(newComment)) || !isCurrent()) return false;
      const comment = await commentOnIssue(issueId, newComment.value, client);
      if (isCurrent() && issue.value) {
        const comments = [...issue.value.comments, comment];
        issue.value = { ...issue.value, comments, comment_count: comments.length };
        newComment.value = '';
        images.clear();
      }
      return true;
    }, '提交评论失败，请检查反馈状态和评论内容后重试。');
  }

  return {
    id,
    issue,
    authors,
    authorAvatars,
    currentUserAvatar,
    loading,
    failure,
    load,
    busy,
    error,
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
  };
}
