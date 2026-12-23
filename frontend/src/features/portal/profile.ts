import { useNotify } from '@/shared/notify';
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { ApiError, apiErrorMessage } from '@/api/errors';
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

export function formatSolveRate(stats: PublicProfile['stats']) {
  if (stats.submission_count === 0) return '0.0';
  return ((stats.solved_count / stats.submission_count) * 100).toFixed(1);
}

export function usePublicProfile() {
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

  async function loadProfile() {
    loading.value = true;
    failed.value = false;
    notFound.value = false;
    profile.value = null;
    if (userId.value === null) {
      notFound.value = true;
      loading.value = false;
      return;
    }
    try {
      profile.value = await getPublicProfile(userId.value);
    } catch (error) {
      if (error instanceof ApiError && error.status === 404) notFound.value = true;
      else failed.value = true;
      notify.error(apiErrorMessage(error, notFound.value ? '用户不存在。' : '个人资料加载失败。'));
    } finally {
      loading.value = false;
    }
  }

  watch(userId, () => void loadProfile(), { immediate: true });

  return { profile, loading, failed, notFound, avatarUrl, isOwnProfile, loadProfile };
}

export function useProfileSettings() {
  const auth = useAuthSession();
  const policy = useFeaturePolicy();
  const profileBlocked = computed(() => policy.blocked('allow_profile_update'));
  const avatarBlocked = computed(() => policy.blocked('allow_avatar_upload'));
  const router = useRouter();
  const current = ref<CurrentUser | null>(null);
  const loading = ref(true);
  const loadFailed = ref(false);
  const notify = useNotify();
  const editMode = ref(false);
  const saving = ref(false);
  const uploading = ref(false);
  const errorMessage = ref('');
  const successMessage = ref('');
  watch(
    errorMessage,
    (message) => {
      if (message) notify.error(message);
    },
    { flush: 'sync' },
  );
  watch(
    successMessage,
    (message) => {
      if (message) notify.success(message);
    },
    { flush: 'sync' },
  );
  watch(profileBlocked, (closed) => {
    if (closed && !errorMessage.value) notify.warn('当前暂不允许修改个人资料。');
    if (!closed && errorMessage.value === '当前暂不允许修改个人资料。') errorMessage.value = '';
  });
  watch(avatarBlocked, (closed) => {
    if (closed && !errorMessage.value) notify.warn('当前暂不允许上传头像。');
    if (!closed && errorMessage.value === '当前暂不允许上传头像。') errorMessage.value = '';
  });
  watch(
    policy.failed,
    (failed) => {
      if (failed) notify.error('暂时无法读取个人资料设置。');
    },
    { immediate: true },
  );
  const selectedFile = ref<File | null>(null);
  const previewUrl = ref<string | null>(null);
  const draft = reactive({
    nickname: '',
    email: '',
    school: '',
    major: '',
    realName: '',
    signature: '',
  });
  const hasNicknamePermission = computed(() => {
    const user = current.value;
    if (!user) return false;
    return user.perms.includes('user:update:nickname');
  });
  const displayedAvatar = computed(
    () => previewUrl.value || safeAvatarUrl(current.value?.avatar_url),
  );
  const maxAvatarBytes = 10 * 1024 * 1024;
  const acceptedAvatarTypes = new Set(['image/jpeg', 'image/png', 'image/gif', 'image/webp']);

  function fillDraft(user: CurrentUser) {
    draft.nickname = user.nickname;
    draft.email = user.email ?? '';
    draft.school = user.profile.school ?? '';
    draft.major = user.profile.major ?? '';
    draft.realName = user.profile.real_name ?? '';
    draft.signature = user.profile.signature ?? '';
  }

  function releasePreview() {
    if (previewUrl.value) URL.revokeObjectURL(previewUrl.value);
    previewUrl.value = null;
  }

  function failExpiredSession() {
    auth.invalidateSession();
    void router.replace({ path: '/login', query: { redirect: '/settings/profile' } });
  }

  async function loadProfile(preserveDraft = false) {
    loading.value = true;
    loadFailed.value = false;
    try {
      const user = await getCurrentProfile();
      current.value = user;
      auth.state.user = user;
      if (!preserveDraft) fillDraft(user);
    } catch (error) {
      if (error instanceof ApiError && error.status === 401) failExpiredSession();
      else loadFailed.value = true;
      notify.error(apiErrorMessage(error, '个人资料加载失败。'));
    } finally {
      loading.value = false;
    }
  }

  function beginEdit() {
    if (!current.value || profileBlocked.value) return;
    fillDraft(current.value);
    errorMessage.value = '';
    successMessage.value = '';
    editMode.value = true;
  }

  function cancelEdit() {
    if (current.value) fillDraft(current.value);
    errorMessage.value = '';
    editMode.value = false;
  }

  async function saveProfile() {
    if (!current.value || saving.value || profileBlocked.value) return;
    errorMessage.value = '';
    successMessage.value = '';
    const nickname = draft.nickname.trim();
    if (hasNicknamePermission.value && nickname !== current.value.nickname && nickname.length < 2) {
      errorMessage.value = '昵称须至少为 2 个字符。';
      return;
    }
    const body: ProfileUpdate = {};
    const email = draft.email.trim();
    if (email !== (current.value.email ?? '')) body.email = email;
    if (hasNicknamePermission.value && nickname !== current.value.nickname)
      body.nickname = nickname;

    const profile: NonNullable<ProfileUpdate['profile']> = {};
    const fields = [
      ['school', draft.school, current.value.profile.school ?? ''],
      ['major', draft.major, current.value.profile.major ?? ''],
      ['real_name', draft.realName, current.value.profile.real_name ?? ''],
      ['signature', draft.signature, current.value.profile.signature ?? ''],
    ] as const;
    for (const [key, value, savedValue] of fields) {
      if (value !== savedValue) profile[key] = value;
    }
    if (Object.keys(profile).length > 0) body.profile = profile;

    if (Object.keys(body).length === 0) {
      editMode.value = false;
      return;
    }
    saving.value = true;
    try {
      await updateCurrentProfile(body);
      current.value = await getCurrentProfile();
      auth.state.user = current.value;
      fillDraft(current.value);
      editMode.value = false;
      successMessage.value = '资料已保存。';
    } catch (error) {
      if (error instanceof ApiError && error.status === 401) failExpiredSession();
      else if (
        error instanceof ApiError &&
        error.status === 403 &&
        error.code === 'FEATURE_DISABLED'
      ) {
        errorMessage.value = '当前暂不允许修改个人资料。';
        void policy.reject('allow_profile_update');
      } else {
        errorMessage.value = authErrorMessage(error, 'profile');
        if (error instanceof ApiError && error.status === 503) policy.retry();
      }
    } finally {
      saving.value = false;
    }
  }

  function selectAvatar(file: File) {
    if (avatarBlocked.value) return;
    if (!acceptedAvatarTypes.has(file.type)) {
      errorMessage.value = '头像仅支持 JPEG、PNG、GIF 或 WebP 图片。';
      return;
    }
    if (file.size > maxAvatarBytes) {
      errorMessage.value = '头像文件不能超过 10 MiB。';
      return;
    }
    releasePreview();
    selectedFile.value = file;
    previewUrl.value = URL.createObjectURL(file);
    errorMessage.value = '';
    successMessage.value = '';
  }

  async function saveAvatar() {
    if (!selectedFile.value || uploading.value || avatarBlocked.value) return;
    uploading.value = true;
    errorMessage.value = '';
    successMessage.value = '';
    try {
      await uploadAvatar(selectedFile.value);
      releasePreview();
      selectedFile.value = null;
      await loadProfile(editMode.value);
      successMessage.value = '头像已更新。';
    } catch (error) {
      if (error instanceof ApiError && error.status === 401) failExpiredSession();
      else if (
        error instanceof ApiError &&
        error.status === 403 &&
        error.code === 'FEATURE_DISABLED'
      ) {
        errorMessage.value = '当前暂不允许上传头像。';
        void policy.reject('allow_avatar_upload');
      } else if (error instanceof ApiError && error.status === 503) {
        errorMessage.value = '暂时无法确认头像上传设置，请稍后重试。';
        policy.retry();
      } else errorMessage.value = '头像上传失败，请确认图片有效后重试。';
    } finally {
      uploading.value = false;
    }
  }

  function cancelAvatar() {
    releasePreview();
    selectedFile.value = null;
  }

  onMounted(() => void loadProfile());
  onBeforeUnmount(releasePreview);

  return {
    current,
    loading,
    loadFailed,
    editMode,
    saving,
    uploading,
    errorMessage,
    successMessage,
    selectedFile,
    draft,
    hasNicknamePermission,
    displayedAvatar,
    profileBlocked,
    avatarBlocked,
    policyFailed: policy.failed,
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
