<script setup lang="ts">
import { computed } from 'vue';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import ConfirmDialog from 'primevue/confirmdialog';
import { useConfirm } from 'primevue/useconfirm';
import ProgressBar from 'primevue/progressbar';
import Tag from 'primevue/tag';
import vTooltip from 'primevue/tooltip';
import type { OnlineUser } from '@/features/admin/api';
import { useOnlineUsers } from '@/features/admin/security';
import { formatAuditDate as formatDate } from '../presentation';

const {
  permits,
  canView,
  page: currentPage,
  pageSize,
  query,
  action,
  disconnect,
} = useOnlineUsers();
const { data, loading, error, load: loadData } = query;
const { busy } = action;
const users = computed(() => data.value?.items ?? []);
const total = computed(() => data.value?.total ?? 0);

function onPage(event: { page: number; rows: number }) {
  pageSize.value = event.rows;
  currentPage.value = event.page + 1;
}

const confirm = useConfirm();

function confirmDisconnect(user: OnlineUser) {
  confirm.require({
    group: 'admin-online',
    header: '确认操作',
    message: `确定使用户 ${user.username} 的在线会话失效？`,
    icon: 'pi pi-exclamation-triangle',
    acceptProps: { label: '确认下线', severity: 'danger' },
    rejectProps: { label: '取消', severity: 'secondary' },
    accept: () => void disconnect(user.user_id),
  });
}

function formatDuration(seconds: number) {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  return hours > 0 ? `${hours}小时 ${minutes}分` : `${minutes}分钟`;
}

function calculateProgress(seconds: number) {
  return Math.max(
    0,
    Math.min(100, Math.round((seconds / Math.max(1, data.value?.token_ttl_secs ?? 1)) * 100)),
  );
}

function getTokenProgressClass(seconds: number) {
  if (seconds < 300) return 'bg-red-500 !bg-red-500';
  if (seconds < 900) return 'bg-orange-500 !bg-orange-500';
  return 'bg-green-500 !bg-green-500';
}

function getTokenTimeClass(seconds: number) {
  if (seconds < 300) return 'text-red-500 font-bold';
  if (seconds < 900) return 'text-orange-500';
  return 'text-green-600 dark:text-green-400';
}
</script>

<template>
  <div v-if="canView" class="w-full min-w-0 p-4">
    <ConfirmDialog group="admin-online" />
    <div class="grid grid-cols-1 md:grid-cols-2 gap-4 mb-6">
      <div
        class="bg-white dark:bg-gray-800 rounded-lg shadow p-4 flex items-center justify-between border-l-4 border-blue-500"
      >
        <div>
          <span class="block text-gray-500 dark:text-gray-400 text-sm font-medium mb-1"
            >当前在线人数</span
          >
          <span class="text-2xl font-bold text-gray-800 dark:text-white">{{
            data?.total ?? '—'
          }}</span>
        </div>
        <div
          class="w-12 h-12 rounded-full bg-blue-100 dark:bg-blue-900 flex items-center justify-center text-blue-500 dark:text-blue-300"
        >
          <i class="pi pi-users text-xl"></i>
        </div>
      </div>
      <div
        class="bg-white dark:bg-gray-800 rounded-lg shadow p-4 flex items-center justify-between border-l-4 border-red-500"
      >
        <div>
          <span class="block text-gray-500 dark:text-gray-400 text-sm font-medium mb-1"
            >在线管理员</span
          >
          <span class="text-2xl font-bold text-gray-800 dark:text-white">
            {{ data?.online_admin_count ?? '—' }}
          </span>
        </div>
        <div
          class="w-12 h-12 rounded-full bg-red-100 dark:bg-red-900 flex items-center justify-center text-red-500 dark:text-red-300"
        >
          <i class="pi pi-shield text-xl"></i>
        </div>
      </div>
    </div>

    <div class="bg-white dark:bg-gray-800 rounded-lg shadow">
      <div
        class="p-4 border-b border-gray-200 dark:border-gray-700 flex flex-wrap justify-between items-center gap-2"
      >
        <h2 class="text-lg font-semibold text-gray-800 dark:text-white">在线用户列表</h2>
        <Button
          icon="pi pi-refresh"
          label="刷新数据"
          @click="loadData"
          :loading="loading"
          size="small"
          text
        />
      </div>

      <Button v-if="error" label="重试" text @click="loadData" />
      <DataTable
        v-else
        :value="users"
        :loading="loading"
        stripedRows
        paginator
        lazy
        :rows="pageSize"
        :first="(currentPage - 1) * pageSize"
        :totalRecords="total"
        :rowsPerPageOptions="[10, 20, 50]"
        tableStyle="min-width: 42rem"
        :pt="{
          tableContainer: {
            class: 'overflow-x-auto',
            tabindex: 0,
            role: 'region',
            'aria-label': '在线用户表格',
          },
        }"
        @page="onPage"
      >
        <template #empty>
          <div v-if="!loading" class="text-center p-4">暂无在线用户</div>
        </template>

        <Column field="user_id" header="ID" style="width: 6%"></Column>

        <Column field="username" header="用户名" style="width: 18%">
          <template #body="slotProps">
            <div class="flex items-center gap-2">
              <span class="font-medium">{{ slotProps.data.username }}</span>
              <Tag
                v-for="role in slotProps.data.roles"
                :key="role"
                :value="role"
                rounded
                class="text-xs"
              />
            </div>
          </template>
        </Column>

        <Column
          field="nickname"
          header="昵称"
          class="min-w-24 [overflow-wrap:anywhere]"
          style="width: 15%"
        />

        <Column field="login_at" header="登录时间" style="width: 16%">
          <template #body="slotProps">
            {{ formatDate(slotProps.data.login_at) }}
          </template>
        </Column>

        <Column field="login_ip" header="登录IP" style="width: 12%">
          <template #body="slotProps">
            <div class="flex items-center gap-2">
              <i class="pi pi-globe text-gray-400"></i>
              <span>{{ slotProps.data.login_ip }}</span>
            </div>
          </template>
        </Column>

        <Column field="ttl_secs" header="Token剩余时间" class="min-w-28" style="width: 20%">
          <template #body="slotProps">
            <div class="flex flex-col gap-1">
              <span :class="getTokenTimeClass(slotProps.data.ttl_secs)">
                {{ formatDuration(slotProps.data.ttl_secs) }}
              </span>
              <ProgressBar
                :value="calculateProgress(slotProps.data.ttl_secs)"
                :showValue="false"
                style="height: 4px"
                aria-label="Token 剩余时间比例"
                :pt="{ value: { class: getTokenProgressClass(slotProps.data.ttl_secs) } }"
              />
            </div>
          </template>
        </Column>

        <Column header="操作" style="width: 5%" align="center">
          <template #body="slotProps">
            <Button
              v-if="permits('online:delete')"
              icon="pi pi-trash"
              severity="danger"
              rounded
              text
              aria-label="下线用户"
              v-tooltip.top="'删除Token'"
              :disabled="busy"
              @click="confirmDisconnect(slotProps.data)"
            />
          </template>
        </Column>
      </DataTable>
    </div>
  </div>
</template>
