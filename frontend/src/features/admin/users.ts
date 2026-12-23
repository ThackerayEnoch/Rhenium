import { useNotify } from '@/shared/notify';
import { computed, reactive, ref, watch } from 'vue';
import { canOpenAdminPage, isSysadmin } from './access';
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
  const { user, permits } = useAdminActor();
  const pageSize = 15;
  const page = ref(1);
  const content = ref('');
  const keyword = ref('');
  const selectedUser = ref<AdminUser>();
  const dialog = ref<UserAction>();
  const selectedRoleIds = ref<number[]>([]);
  const nickname = ref('');
  const newPassword = ref('');
  const expireTime = ref<Date | null>(null);
  const form = reactive({ username: '', password: '', nickname: '', email: '', major: '' });
  const query = useAdminQuery(() => listUsers(page.value, pageSize, keyword.value || undefined));
  const roles = useAdminQuery(listRoles);
  let roleLoad: Promise<void> | undefined;
  const { busy, error, run } = useAdminAction();
  const notify = useNotify();

  const actorId = computed(() => user.value?.id);
  const canView = computed(() => permits('user:view:all'));
  watch(
    [actorId, canView],
    () => {
      query.clear();
      roles.clear();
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
  const roleOptions = computed(
    () =>
      roles.data.value?.filter(
        (role) =>
          role.is_enabled && (isSysadmin(user.value) || !['sysadmin', 'admin'].includes(role.code)),
      ) ?? [],
  );
  const roleSelectionComplete = computed(
    () =>
      !!selectedUser.value &&
      !!roles.data.value &&
      !roles.loading.value &&
      selectedUser.value.roles.every((role) =>
        roleOptions.value.some(({ code }) => code === role.code),
      ),
  );

  function canUpdate(row: AdminUser) {
    return (
      permits('user:update') &&
      (isSysadmin(user.value) ||
        !row.roles.some(({ code }) => ['sysadmin', 'admin'].includes(code)))
    );
  }

  function canAssign(row: AdminUser) {
    return (
      assigning.value &&
      (isSysadmin(user.value) ||
        !row.roles.some(({ code }) => ['sysadmin', 'admin'].includes(code)))
    );
  }

  function search() {
    if (!canView.value) return;
    const next = content.value.trim();
    if (page.value === 1 && keyword.value === next) void query.load();
    page.value = 1;
    keyword.value = next;
  }

  function close() {
    if (busy.value) return;
    dialog.value = undefined;
    selectedUser.value = undefined;
    form.password = '';
    newPassword.value = '';
    error.value = '';
  }

  async function open(action: UserAction, row?: AdminUser) {
    close();
    selectedUser.value = row;
    dialog.value = action;
    nickname.value = row?.nickname ?? '';
    expireTime.value = row?.expire_at ? new Date(row.expire_at) : null;
    selectedRoleIds.value = [];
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
          createUser({
            username: form.username.trim(),
            password: form.password,
            nickname: form.nickname.trim() || undefined,
            email: form.email.trim() || undefined,
            profile: form.major.trim() ? { major: form.major.trim() } : undefined,
            expire_at: expireTime.value?.toISOString(),
          }),
        ))
      )
        return;
    } else if (row && action === 'roles') {
      if (!canAssign(row) || !roleSelectionComplete.value || !selectedRoleIds.value.length) return;
      if (!(await run(() => replaceUserRoles(row.id, selectedRoleIds.value)))) return;
    } else if (row && canUpdate(row)) {
      if (action === 'password' && !newPassword.value) return;
      const changes = {
        nickname: action === 'nickname' ? nickname.value.trim() : undefined,
        reset_password: action === 'password' ? newPassword.value : undefined,
        is_disabled: action === 'status' ? !row.is_disabled : undefined,
        expire_at: action === 'expire' ? expireTime.value?.toISOString() : undefined,
        clear_expire_at: action === 'expire' && expireTime.value === null ? true : undefined,
      };
      if (!(await run(() => updateUser(row.id, changes)))) return;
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
    nickname,
    newPassword,
    expireTime,
    form,
    open,
    close,
    save,
    busy,
    error,
  };
}
