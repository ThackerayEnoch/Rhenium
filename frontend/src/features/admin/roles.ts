import { useNotify } from '@/shared/notify';
import { computed, ref, watch } from 'vue';
import {
  listPermissions,
  listRoleMembers,
  listRoles,
  replaceRolePermissions,
  rolePermissions,
  type Permission,
  type Role,
} from './api';
import { useAdminAction, useAdminActor, useAdminQuery } from './requests';

export function filterPermissions(rows: readonly Permission[], keyword: string) {
  const value = keyword.trim().toLocaleLowerCase();
  return rows.filter(
    ({ name, code }) =>
      name.toLocaleLowerCase().includes(value) || code.toLocaleLowerCase().includes(value),
  );
}

export function useRoleAdmin() {
  const { permits } = useAdminActor();
  const selectedRole = ref<Role>();
  const selectedPermissions = ref<Permission[]>([]);
  const editing = ref(false);
  const memberPage = ref(1);
  const list = useAdminQuery(listRoles);
  const catalog = useAdminQuery(listPermissions);
  const bindings = useAdminQuery(() =>
    selectedRole.value ? rolePermissions(selectedRole.value.id) : Promise.resolve([]),
  );
  const members = useAdminQuery(() =>
    selectedRole.value
      ? listRoleMembers(selectedRole.value.id, memberPage.value, 10)
      : Promise.resolve(undefined),
  );
  const action = useAdminAction();
  const notify = useNotify();
  const canInspect = computed(() => permits('role:view:all'));
  const canWrite = computed(
    () =>
      canInspect.value &&
      permits('role:update') &&
      permits('perm:view') &&
      !!selectedRole.value &&
      selectedRole.value.code !== 'sysadmin' &&
      !!bindings.data.value &&
      !bindings.loading.value &&
      !bindings.error.value,
  );

  void list.load().then(() => {
    selectedRole.value = list.data.value?.[0];
  });
  watch(selectedRole, () => {
    editing.value = false;
    bindings.clear();
    if (selectedRole.value && canInspect.value) void bindings.load();
    if (memberPage.value !== 1) memberPage.value = 1;
    else reloadMembers();
  });

  function reloadMembers() {
    members.clear();
    if (selectedRole.value && canInspect.value) void members.load();
  }
  watch(memberPage, reloadMembers);

  async function openEditor() {
    if (!canWrite.value) return;
    selectedPermissions.value = bindings.data.value ?? [];
    action.error.value = '';
    editing.value = true;
    await catalog.load();
  }

  async function save() {
    const role = selectedRole.value;
    if (!role || !canWrite.value || !catalog.data.value || catalog.loading.value) return;
    if (
      await action.run(() =>
        replaceRolePermissions(
          role.id,
          selectedPermissions.value.map(({ id }) => id),
        ),
      )
    ) {
      notify.success('角色权限已保存。');
      editing.value = false;
      void bindings.load();
    }
  }

  return {
    list,
    catalog,
    bindings,
    members,
    selectedRole,
    selectedPermissions,
    editing,
    memberPage,
    canInspect,
    canWrite,
    action,
    openEditor,
    save,
  };
}
