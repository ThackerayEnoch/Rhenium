import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, onBeforeUnmount, reactive, ref, watch, type Ref } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { ApiError, apiErrorMessage, isAuthHandled } from '@/api/errors';
import { authErrorMessage } from '@/features/auth/messages';
import { useAuthSession } from '@/features/auth/injection';
import { useFeaturePolicy } from '@/features/policy/queries';
import {
  getCurrentProfile,
  getPublicProfile,
  safeAvatarUrl,
  updateCurrentProfile,
  uploadAvatar,
  type CurrentUser,
  type ProfileUpdate,
  type PublicProfile,
} from './api';
import { renameAvatarFile } from './avatarCrop';

export function formatSolveRate(stats: PublicProfile['stats']) {
  if (stats.submission_count === 0) return '0.0';
  return ((stats.solved_count / stats.submission_count) * 100).toFixed(1);
}

const EXEMPT_ROLES = new Set(['sysadmin', 'admin', 'problem_editor', 'teacher']);

export function usePublicProfile() {
  const client = useApiClient();
  const route = useRoute();
  const auth = useAuthSession();
  const profile = ref<PublicProfile | null>(null);
  const loading = ref(true);
  const failed = ref(false);
  const notify = useNotify();
  const notFound = ref(false);
  const userId = computed(() => {
    const raw = route.params.userId;
    const value = Array.isArray(raw) ? raw[0] : raw;
    if (!value || !/^\d+$/.test(value)) return null;
    const parsed = Number(value);
    return Number.isSafeInteger(parsed) && parsed > 0 ? parsed : null;
  });
  const avatarUrl = computed(() => safeAvatarUrl(profile.value?.avatar_url));
  const isOwnProfile = computed(
    () => profile.value !== null && auth.state.user?.id === profile.value.id,
  );

  let request = 0;
  async function loadProfile() {
    const version = ++request;
    const id = userId.value;
    loading.value = true;
    failed.value = false;
    notFound.value = false;
    profile.value = null;
    if (id === null) {
      notFound.value = true;
      loading.value = false;
      return;
    }
    try {
      const result = await getPublicProfile(id, client);
      if (version === request) profile.value = result;
    } catch (error) {
      if (version !== request || isAuthHandled(error)) return;
      if (error instanceof ApiError && error.status === 404) notFound.value = true;
      else failed.value = true;
      notify.error(apiErrorMessage(error, notFound.value ? '用户不存在。' : '个人资料加载失败。'));
    } finally {
      if (version === request) loading.value = false;
    }
  }

  watch(userId, () => void loadProfile(), { immediate: true });

  function updateProfile(user: CurrentUser) {
    if (profile.value?.id !== user.id) return;
    const { nickname, email, avatar_url, profile: fields, roles } = user;
    profile.value = { ...profile.value, nickname, email, avatar_url, profile: fields, roles };
  }

  return {
    profile,
    loading,
    failed,
    notFound,
    avatarUrl,
    isOwnProfile,
    loadProfile,
    updateProfile,
  };
}

export function useProfileSettings(
  profile: () => PublicProfile,
  editMode: Ref<boolean>,
  onUpdated: (user: CurrentUser) => void,
) {
  const client = useApiClient();
  const auth = useAuthSession();
  const router = useRouter();
  const route = useRoute();
  const policy = useFeaturePolicy();
  const notify = useNotify();
  const current = computed(() => {
    const user = auth.state.user;
    return auth.state.status === 'authenticated' && user?.id === profile().id ? user : null;
  });
  const isPolicyExempt = computed(
    () =>
      current.value?.roles.some((role) =>
        EXEMPT_ROLES.has(typeof role === 'string' ? role : role.code),
      ) ?? false,
  );
  const profileBlocked = computed(
    () => !isPolicyExempt.value && policy.blocked('allow_profile_update'),
  );
  const avatarBlocked = computed(
    () => !isPolicyExempt.value && policy.blocked('allow_avatar_upload'),
  );
  const policyFailed = computed(() => !isPolicyExempt.value && policy.failed.value);
  const saving = ref(false);
  const uploading = ref(false);
  const busy = computed(() => saving.value || uploading.value);
  const selectedFile = ref<File | null>(null);
  const previewUrl = ref<string | null>(null);
  const draft = reactive({ nickname: '', email: '', school: '', real_name: '', signature: '' });
  const hasNicknamePermission = computed(
    () => current.value?.perms.includes('user:update:nickname') ?? false,
  );
  const maxAvatarBytes = 10 * 1024 * 1024;
  const acceptedAvatarTypes = new Set(['image/jpeg', 'image/png', 'image/gif', 'image/webp']);
  const editableFields = ['school', 'real_name', 'signature'] as const;
  const profileClosed = '当前暂不允许修改个人资料。';
  const avatarClosed = '当前暂不允许上传头像。';

  watch(policyFailed, (failed) => {
    if (failed) notify.error('暂时无法读取个人资料设置。');
  });
  watch(policy.state('allow_profile_update'), (status) => {
    if (status === 'closed' && !isPolicyExempt.value) notify.warn(profileClosed);
  });
  watch(policy.state('allow_avatar_upload'), (status) => {
    if (status === 'closed' && !isPolicyExempt.value) notify.warn(avatarClosed);
  });

  function beginEdit() {
    if (!current.value || profileBlocked.value || busy.value) return;
    const user = profile();
    draft.nickname = user.nickname;
    draft.email = user.email ?? '';
    for (const key of editableFields) draft[key] = user.profile[key] ?? '';
    editMode.value = true;
  }

  function cancelEdit() {
    editMode.value = false;
  }

  async function refreshCurrentUser(user: NonNullable<typeof current.value>) {
    const updated = await getCurrentProfile(client);
    if (
      auth.state.status !== 'authenticated' ||
      auth.state.user !== user ||
      updated.id !== user.id
    ) {
      return false;
    }
    auth.state.user = updated;
    onUpdated(updated);
    return true;
  }

  function handleWriteError(
    error: unknown,
    user: NonNullable<typeof current.value>,
    field: 'allow_profile_update' | 'allow_avatar_upload',
  ) {
    if (auth.state.user !== user || isAuthHandled(error)) return;
    if (error instanceof ApiError && error.status === 401) {
      const redirect = route.fullPath;
      auth.invalidateSession();
      void router.replace({ path: '/login', query: { redirect } });
    } else if (
      error instanceof ApiError &&
      error.status === 403 &&
      error.code === 'FEATURE_DISABLED'
    ) {
      // A non-exempt account gets its warning from the policy status transition.
      if (isPolicyExempt.value || policy.state(field).value === 'closed') {
        notify.warn(field === 'allow_profile_update' ? profileClosed : avatarClosed);
      }
      void policy.reject(field);
    } else {
      if (error instanceof ApiError && error.status === 503) policy.retry();
      notify.error(
        field === 'allow_profile_update'
          ? authErrorMessage(error, 'profile')
          : apiErrorMessage(error, '头像上传失败，请确认图片有效后重试。'),
      );
    }
  }

  async function saveProfile() {
    const user = current.value;
    if (!user || busy.value || profileBlocked.value || !editMode.value) return;
    const saved = profile();
    const body: ProfileUpdate = {};
    const nickname = draft.nickname.trim();
    if (hasNicknamePermission.value && nickname !== saved.nickname) {
      if (nickname.length < 2) {
        notify.error('昵称须至少为 2 个字符。');
        return;
      }
      body.nickname = nickname;
    }
    const email = draft.email.trim();
    if (email !== (saved.email ?? '')) body.email = email;

    const fields: NonNullable<ProfileUpdate['profile']> = {};
    for (const key of editableFields) {
      if (draft[key] !== (saved.profile[key] ?? '')) fields[key] = draft[key];
    }
    if (Object.keys(fields).length > 0) body.profile = fields;
    if (Object.keys(body).length === 0) {
      cancelEdit();
      return;
    }

    saving.value = true;
    try {
      await updateCurrentProfile(body, client);
      if (await refreshCurrentUser(user)) {
        cancelEdit();
        notify.success('资料已保存。');
      }
    } catch (error) {
      handleWriteError(error, user, 'allow_profile_update');
    } finally {
      saving.value = false;
    }
  }

  function cancelAvatar() {
    if (previewUrl.value) URL.revokeObjectURL(previewUrl.value);
    previewUrl.value = null;
    selectedFile.value = null;
  }

  function selectAvatar(file: File) {
    if (!current.value || busy.value || avatarBlocked.value) return;
    if (!acceptedAvatarTypes.has(file.type)) {
      notify.error('头像仅支持 JPEG、PNG、GIF 或 WebP 图片。');
      return;
    }
    if (file.size > maxAvatarBytes) {
      notify.error('头像文件不能超过 10 MiB。');
      return;
    }
    cancelAvatar();
    selectedFile.value = file;
    previewUrl.value = URL.createObjectURL(file);
  }

  async function saveAvatar(preparedFile?: File) {
    const user = current.value;
    const target = preparedFile ?? selectedFile.value;
    if (!user || !target || busy.value || avatarBlocked.value) return;
    const uploadFile = preparedFile ?? renameAvatarFile(target, user.id);
    uploading.value = true;
    try {
      await uploadAvatar(uploadFile, client);
      cancelAvatar();
      if (await refreshCurrentUser(user)) notify.success('头像已更新。');
    } catch (error) {
      handleWriteError(error, user, 'allow_avatar_upload');
    } finally {
      uploading.value = false;
    }
  }

  onBeforeUnmount(cancelAvatar);

  return {
    saving,
    uploading,
    busy,
    selectedFile,
    previewUrl,
    draft,
    hasNicknamePermission,
    profileBlocked,
    avatarBlocked,
    policyFailed,
    policyPending: policy.pending,
    retryPolicy: policy.retry,
    beginEdit,
    cancelEdit,
    saveProfile,
    selectAvatar,
    saveAvatar,
    cancelAvatar,
  };
}
