import { useApiClient } from '@/api/client';
import { ApiError, isAuthHandled } from '@/api/errors';
import { useNotify } from '@/shared/notify';
import { computed, reactive, ref, watch } from 'vue';
import {
  canModifyUser,
  canOpenAdminPage,
  isAdmin,
  isSysadmin,
  isTeacherOnlyAssigner,
  maxRoleRank,
} from './access';
import {
  createUser,
  listRoles,
  listUsers,
  replaceUserRoles,
  updateUser,
  type AdminUser,
} from './api';
import { useAdminAction, useAdminActor, useAdminQuery } from './requests';

type UserAction = 'create' | 'nickname' | 'password' | 'roles' | 'expire' | 'status';

export function useAdminUsers() {
  const client = useApiClient();
  const { user, permits } = useAdminActor();
  const pageSize = 15;
  const page = ref(1);
  const content = ref('');
  const keyword = ref('');
  const selectedUser = ref<AdminUser>();
  const dialog = ref<UserAction>();
  const selectedRoleIds = ref<number[]>([]);
  const teacherGrantChecked = ref(false);
  const nickname = ref('');
  const newPassword = ref('');
  const resetMode = ref<'custom' | 'owner_default'>('custom');
  const expireTime = ref<Date | null>(null);
  const form = reactive({ username: '', password: '', nickname: '', email: '', major: '' });
  const query = useAdminQuery(() =>
    listUsers(page.value, pageSize, keyword.value || undefined, client),
  );
  const roles = useAdminQuery(() => listRoles(client));
  let roleLoad: Promise<void> | undefined;
  const { busy, error, run, clear } = useAdminAction();
  const notify = useNotify();

  const actorId = computed(() => user.value?.id);
  const canView = computed(() => permits('user:view:all'));
  watch(
    [actorId, canView],
    () => {
      query.clear();
      roles.clear();
      clear();
      close();
    },
    { flush: 'sync' },
  );
  watch(
    [keyword, page, actorId, canView],
    () => {
      if (canView.value) void query.load();
    },
    { immediate: true },
  );
  const displayedUsers = computed(() => query.data.value?.items ?? []);
  const total = computed(() => query.data.value?.total ?? 0);
  const assigning = computed(() => permits('role:assign') && canOpenAdminPage(user.value, 'Roles'));
  const teacherAssignMode = computed(() => isTeacherOnlyAssigner(user.value));
  const roleOptions = computed(
    () =>
      roles.data.value?.filter(
        (role) =>
          role.is_enabled && (isSysadmin(user.value) || !['sysadmin', 'admin'].includes(role.code)),
      ) ?? [],
  );
  const teacherRoleOption = computed(() =>
    roles.data.value?.find((role) => role.is_enabled && role.code === 'teacher'),
  );
  const userRoleOption = computed(() =>
    roles.data.value?.find((role) => role.is_enabled && role.code === 'user'),
  );
  const lockedNonTeacherRoles = computed(
    () => selectedUser.value?.roles.filter((role) => role.code !== 'teacher') ?? [],
  );
  const teacherRevokeFallsBackToUser = computed(
    () =>
      teacherAssignMode.value &&
      !teacherGrantChecked.value &&
      lockedNonTeacherRoles.value.length === 0,
  );
  const roleSelectionComplete = computed(() => {
    const target = selectedUser.value;
    if (!target || !roles.data.value || roles.loading.value) return false;
    if (teacherAssignMode.value) {
      if (!teacherRoleOption.value) return false;
      if (lockedNonTeacherRoles.value.length === 0 && !userRoleOption.value) return false;
      return target.roles.every((role) =>
        roles.data.value?.some((opt) => opt.is_enabled && opt.code === role.code),
      );
    }
    return target.roles.every((role) => roleOptions.value.some(({ code }) => code === role.code));
  });

  function targetRank(row: AdminUser): number {
    return typeof row.max_role_rank === 'number' ? row.max_role_rank : maxRoleRank(row.roles);
  }

  function canUpdate(row: AdminUser) {
    return canModifyUser(user.value, row);
  }

  function canAssign(row: AdminUser) {
    if (!assigning.value) return false;
    if (isSysadmin(user.value)) return true;
    if (isAdmin(user.value)) return targetRank(row) < 4;
    if (teacherAssignMode.value) {
      return row.id !== user.value?.id && targetRank(row) <= 2;
    }
    return false;
  }

  function search() {
    if (!canView.value) return;
    const next = content.value.trim();
    if (page.value === 1 && keyword.value === next) void query.load();
    page.value = 1;
    keyword.value = next;
  }

  function setResetMode(mode: typeof resetMode.value) {
    newPassword.value = '';
    resetMode.value = mode;
  }

  function close() {
    if (busy.value) return;
    dialog.value = undefined;
    selectedUser.value = undefined;
    form.password = '';
    setResetMode('custom');
    error.value = '';
  }

  async function open(action: UserAction, row?: AdminUser) {
    if (busy.value) return;
    close();
    selectedUser.value = row;
    dialog.value = action;
    nickname.value = row?.nickname ?? '';
    expireTime.value = row?.expire_at ? new Date(row.expire_at) : null;
    selectedRoleIds.value = [];
    teacherGrantChecked.value = !!row?.roles.some((role) => role.code === 'teacher');
    if (action === 'create') {
      Object.assign(form, { username: '', password: '', nickname: '', email: '', major: '' });
    }
    if (action === 'roles' && row) {
      const request = roles.load();
      roleLoad = request;
      await request;
      if (
        request !== roleLoad ||
        dialog.value !== 'roles' ||
        selectedUser.value?.id !== row.id ||
        !roles.data.value
      )
        return;
      selectedRoleIds.value = roleOptions.value
        .filter(({ code }) => row.roles.some((role) => role.code === code))
        .map(({ id }) => id);
      if (!roleSelectionComplete.value) {
        notify.warn('当前用户包含已禁用或不可分配的角色，无法修改角色。');
      }
    }
  }

  async function save() {
    const row = selectedUser.value;
    const action = dialog.value;
    if (action === 'create') {
      if (!permits('user:create') || !form.username.trim() || !form.password) return;
      if (
        !(await run(() =>
          createUser(
            {
              username: form.username.trim(),
              password: form.password,
              nickname: form.nickname.trim() || undefined,
              email: form.email.trim() || undefined,
              profile: form.major.trim() ? { major: form.major.trim() } : undefined,
              expire_at: expireTime.value?.toISOString(),
            },
            client,
          ),
        ))
      )
        return;
    } else if (row && action === 'roles') {
      if (!canAssign(row) || !roleSelectionComplete.value) return;
      let nextRoleIds = selectedRoleIds.value;
      if (teacherAssignMode.value) {
        const lockedIds = (roles.data.value ?? [])
          .filter(
            (opt) =>
              opt.is_enabled &&
              lockedNonTeacherRoles.value.some((bound) => bound.code === opt.code),
          )
          .map((opt) => opt.id);
        if (teacherGrantChecked.value) {
          if (!teacherRoleOption.value) return;
          nextRoleIds = [...new Set([...lockedIds, teacherRoleOption.value.id])];
        } else if (lockedIds.length > 0) {
          nextRoleIds = lockedIds;
        } else if (userRoleOption.value) {
          nextRoleIds = [userRoleOption.value.id];
        } else {
          return;
        }
      }
      if (!nextRoleIds.length) return;
      if (!(await run(() => replaceUserRoles(row.id, nextRoleIds, client)))) return;
    } else if (row && canUpdate(row)) {
      const resetToDefault = action === 'password' && resetMode.value === 'owner_default';
      if (action === 'password' && !resetToDefault && !newPassword.value) return;
      const changes = {
        nickname: action === 'nickname' ? nickname.value.trim() : undefined,
        reset_password: action === 'password' && !resetToDefault ? newPassword.value : undefined,
        reset_password_mode: resetToDefault ? ('OWNER_DEFAULT' as const) : undefined,
        is_disabled: action === 'status' ? !row.is_disabled : undefined,
        expire_at: action === 'expire' ? expireTime.value?.toISOString() : undefined,
        clear_expire_at: action === 'expire' && expireTime.value === null ? true : undefined,
      };
      const ok = await run(async () => {
        try {
          await updateUser(row.id, changes, client);
        } catch (reason) {
          if (isAuthHandled(reason)) throw reason;
          if (action === 'password' && reason instanceof ApiError) {
            if (reason.code === 'INITIAL_PASSWORD_MODE_UNAVAILABLE')
              throw new ApiError(reason.status, reason.code, reason.traceId, reason.message);
            throw new ApiError(reason.status, reason.code, reason.traceId);
          }
          throw reason;
        }
      });
      if (!ok) return;
    } else {
      return;
    }
    notify.success(action === 'create' ? '用户已创建。' : '用户已更新。');
    close();
    void query.load();
  }

  return {
    pageSize,
    page,
    content,
    displayedUsers,
    total,
    query,
    search,
    permits,
    canView,
    canUpdate,
    canAssign,
    selectedUser,
    dialog,
    roles,
    roleOptions,
    roleSelectionComplete,
    selectedRoleIds,
    teacherAssignMode,
    teacherGrantChecked,
    lockedNonTeacherRoles,
    teacherRevokeFallsBackToUser,
    nickname,
    newPassword,
    resetMode,
    setResetMode,
    expireTime,
    form,
    open,
    close,
    save,
    busy,
    error,
  };
}
