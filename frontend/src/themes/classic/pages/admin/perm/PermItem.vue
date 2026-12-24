<script setup lang="ts">
import { computed, ref } from 'vue';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import Dialog from 'primevue/dialog';
import IconField from 'primevue/iconfield';
import InputIcon from 'primevue/inputicon';
import InputText from 'primevue/inputtext';
import { listPermissions, type Permission } from '@/features/admin/api';
import { useApiClient } from '@/api/client';
import { useAdminQuery } from '@/features/admin/requests';
import { filterPermissions } from '@/features/admin/roles';

const client = useApiClient();
const { data, loading, error, load } = useAdminQuery(() => listPermissions(client));
void load();
const searchContext2 = ref('');
const perms = computed(() => filterPermissions(data.value ?? [], searchContext2.value));
const selectedPerm = ref<Permission>();
const viewDialogVisible = ref(false);
function showViewDialog(permission: Permission) {
  selectedPerm.value = permission;
  viewDialogVisible.value = true;
}
</script>

<template>
  <div class="rounded-sm mt-5 mr-4">
    <Button v-if="error" label="重试" text @click="load" />
    <DataTable
      :value="perms"
      :loading="loading"
      stripedRows
      paginator
      :rows="10"
      sortField="code"
      :sortOrder="1"
      class="m-0 p-0"
    >
      <template #header>
        <div class="flex justify-between items-center">
          <span class="text-xl font-bold text-surface-700 dark:text-surface-0">权限管理</span>
          <div class="flex items-center">
            <IconField>
              <InputIcon>
                <i class="pi pi-search" />
              </InputIcon>
              <InputText placeholder="权限搜索" v-model="searchContext2" />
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
      <Column header="操作">
        <template #body="slotProps">
          <button
            aria-label="查看权限"
            @click="showViewDialog(slotProps.data)"
            class="bg-secondary text-xs p-1 rounded-full"
          >
            <i class="pi pi-eye"></i>
          </button>
        </template>
      </Column>
    </DataTable>
    <Dialog
      header="查看权限"
      v-model:visible="viewDialogVisible"
      :modal="true"
      :closable="true"
      class="w-[400px] md:w-[500px] rounded-xl"
    >
      <div class="p-4 space-y-3">
        <div class="grid grid-cols-3 gap-2">
          <label class="font-semibold text-gray-700">权限名:</label>
          <span class="col-span-2 text-gray-900">{{ selectedPerm?.name }}</span>

          <label class="font-semibold text-gray-700">权限串:</label>
          <span class="col-span-2 text-gray-900">{{ selectedPerm?.code }}</span>

          <label class="font-semibold text-gray-700">状态:</label>
          <span class="col-span-2 text-gray-900">{{
            selectedPerm?.is_enabled ? '启用' : '禁用'
          }}</span>

          <label class="font-semibold text-gray-700">描述:</label>
          <span class="col-span-2 text-gray-900">{{ selectedPerm?.description }}</span>

          <label class="font-semibold text-gray-700">创建时间:</label>
          <span class="col-span-2 text-gray-600"></span>

          <label class="font-semibold text-gray-700">修改时间:</label>
          <span class="col-span-2 text-gray-600"></span>
        </div>
      </div>

      <template #footer>
        <div class="flex justify-end space-x-2 p-2">
          <Button label="关闭" severity="secondary" @click="viewDialogVisible = false" />
        </div>
      </template>
    </Dialog>
  </div>
</template>
