<script setup lang="ts">
import { computed, ref } from 'vue';
import { useRoute } from 'vue-router';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import Dialog from 'primevue/dialog';
import IconField from 'primevue/iconfield';
import InputIcon from 'primevue/inputicon';
import InputText from 'primevue/inputtext';
import TreeTable from 'primevue/treetable';
import { filterPermissions, useRoleAdmin } from '@/features/admin/roles';
import UserRoleManage from './UserRoleManage.vue';

const {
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
} = useRoleAdmin();
const { busy, error } = action;
const roles = computed(() => list.data.value ?? []);
const Roleperms = computed(
  () => bindings.data.value?.map((row) => ({ key: String(row.id), data: row })) ?? [],
);
const keyword = ref('');
const route = useRoute();
const showMembers = computed(() => route.query.mode === 'members' && canInspect.value);
const perms = computed(() => filterPermissions(catalog.data.value ?? [], keyword.value));
</script>

<template>
  <p v-if="list.error.value" role="alert">{{ list.error.value }}</p>
  <div class="rounded-sm mr-4">
    <DataTable
      v-model:selection="selectedRole"
      selectionMode="single"
      :metaKeySelection="false"
      dataKey="id"
      :value="roles"
      :loading="list.loading.value"
      stripedRows
      scrollable
      scrollHeight="30%"
      class="m-0 p-0"
    >
      <template #header>
        <div class="flex justify-between items-center">
          <span class="text-xl font-bold text-surface-700 dark:text-surface-0">
            {{ showMembers ? '角色列表' : '角色管理' }}
          </span>
        </div>
      </template>
      <Column field="name" header="角色名"></Column>
      <Column field="description" header="描述">
        <template #body="slotProps">
          <div class="truncate max-w-xs">
            {{ slotProps.data.description }}
          </div>
        </template>
      </Column>
      <Column field="code" header="角色字符串"></Column>
      <Column field="createTime" header="创建时间"></Column>
      <Column field="updateTime" header="更新时间"></Column>
    </DataTable>
  </div>
  <div v-if="!showMembers" class="mr-4 mt-6">
    <TreeTable :value="Roleperms" :loading="bindings.loading.value">
      <template #empty>
        {{ bindings.error.value || (canInspect ? '暂无已授权权限' : '当前权限只允许查看角色列表') }}
      </template>
      <template #header>
        <div class="flex justify-between items-center">
          <div class="flex justify-between items-center">
            <span class="text-xl font-bold text-surface-700 dark:text-surface-0">权限列表</span>
          </div>
          <div class="flex items-center">
            <Button
              v-if="canWrite"
              label="编辑权限"
              icon="pi pi-plus"
              class="p-button-sm p-button-outlined p-button-secondary"
              @click="openEditor"
            />
          </div>
        </div>
      </template>
      <Column field="name" expander header="权限名"></Column>
      <Column field="description" header="描述"></Column>
      <Column field="code" header="权限字符串"></Column>
      <Column field="createTime" header="创建时间"></Column>
      <Column field="updateTime" header="更新时间"></Column>
    </TreeTable>
  </div>
  <UserRoleManage
    v-if="selectedRole && showMembers"
    :members="members.data.value"
    :loading="members.loading.value"
    :error="members.error.value"
    :page="memberPage"
    @page="memberPage = $event"
  />
  <Dialog
    v-model:visible="editing"
    header="编辑权限"
    :style="{ width: '70%' }"
    :modal="true"
    :closable="!busy"
    :closeOnEscape="!busy"
  >
    <DataTable
      v-model:selection="selectedPermissions"
      selectionMode="multiple"
      :metaKeySelection="false"
      dataKey="id"
      :value="perms"
      :loading="catalog.loading.value"
      stripedRows
      paginator
      :rows="10"
      sortField="code"
      :sortOrder="1"
      class="m-0 p-0"
    >
      <template #header>
        <div class="flex justify-between items-center">
          <div class="flex items-center">
            <IconField>
              <InputIcon>
                <i class="pi pi-search" />
              </InputIcon>
              <InputText placeholder="权限搜索" v-model="keyword" />
            </IconField>
          </div>
        </div>
      </template>
      <Column field="name" header="权限名"></Column>
      <Column field="description" header="描述">
        <template #body="slotProps">
          <div class="truncate max-w-xs">
            {{ slotProps.data.description }}
          </div>
        </template>
      </Column>
      <Column field="code" sortable header="权限字符串"></Column>
      <Column field="is_enabled" header="状态">
        <template #body="slotProps">
          <span v-if="slotProps.data.is_enabled">启用</span>
          <span v-else class="text-red-500">禁用</span>
        </template>
      </Column>
      <Column field="createTime" header="创建时间"></Column>
      <Column field="updateTime" header="修改时间"></Column>
      <template #footer>
        <div class="flex justify-end items-center">
          <Button
            label="确认保存"
            icon="pi pi-save"
            class="p-button-sm"
            :loading="busy"
            :disabled="!catalog.data.value || catalog.loading.value"
            @click="save"
          />
          <Button
            label="取消"
            icon="pi pi-times"
            class="ml-2 p-button-sm"
            severity="danger"
            @click="editing = false"
            :disabled="busy"
          />
        </div>
      </template>
    </DataTable>
    <p>保存会替换该角色的权限集合，并使受影响用户的会话失效。</p>
    <p v-if="error || catalog.error.value" role="alert">{{ error || catalog.error.value }}</p>
  </Dialog>
</template>
