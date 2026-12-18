<script setup lang="ts">
import { computed, ref } from 'vue';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import IconField from 'primevue/iconfield';
import InputIcon from 'primevue/inputicon';
import InputText from 'primevue/inputtext';
import type { listRoleMembers } from '@/features/admin/api';

const { members, loading, error, page } = defineProps<{
  members?: Awaited<ReturnType<typeof listRoleMembers>>;
  loading: boolean;
  error: string;
  page: number;
}>();
const emit = defineEmits<{ page: [number] }>();
const searchContext = ref('');
const users = computed(
  () =>
    members?.items.filter(({ username }) =>
      username.toLocaleLowerCase().includes(searchContext.value.trim().toLocaleLowerCase()),
    ) ?? [],
);
</script>

<template>
  <div class="mt-6 mr-4">
    <p v-if="error" role="alert">{{ error }}</p>
    <DataTable
      :value="users"
      :totalRecords="members?.total ?? 0"
      :loading="loading"
      lazy
      :first="(page - 1) * 10"
      @page="emit('page', $event.page + 1)"
      stripedRows
      paginator
      :rows="10"
      responsiveLayout="scroll"
    >
      <template #header>
        <div class="flex justify-between items-center">
          <span class="text-xl font-bold text-surface-700 dark:text-surface-0">用户角色管理</span>
          <div class="flex items-center">
            <IconField>
              <InputIcon>
                <i class="pi pi-search" />
              </InputIcon>
              <InputText placeholder="筛选本页用户名" v-model="searchContext" class="mr-4" />
            </IconField>
          </div>
        </div>
      </template>
      <Column field="username" header="用户名"></Column>
      <Column field="nickname" header="昵称"></Column>
      <Column field="is_disabled" header="状态">
        <template #body="slotProps">
          <span v-if="!slotProps.data.is_disabled" class="text-green-500">正常</span>
          <span v-else class="text-red-500">禁用</span>
        </template>
      </Column>
      <Column field="createTime" header="创建时间"></Column>
      <Column field="updateTime" header="更新时间"></Column>
      <Column header="操作"></Column>
    </DataTable>
  </div>
</template>
