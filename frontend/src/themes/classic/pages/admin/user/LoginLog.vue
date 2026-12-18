<script setup lang="ts">
import { computed } from 'vue';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import IconField from 'primevue/iconfield';
import InputIcon from 'primevue/inputicon';
import InputText from 'primevue/inputtext';
import Paginator from 'primevue/paginator';
import Select from 'primevue/select';
import Tag from 'primevue/tag';
import { exportLoginLogs, useLoginLogs } from '@/features/admin/security';
import { formatAuditDate as formatDate } from '../presentation';

const {
  pageSize,
  searchContent,
  statusFilter,
  query,
  stats: statsQuery,
  refresh: loadData,
  goNext,
  goPrevious,
  next,
  trail,
} = useLoginLogs();
const { data, loading, error } = query;
const { data: stats, error: statsError } = statsQuery;
const { FirstPageLink, PrevPageLink, NextPageLink, CurrentPageReport } = Paginator.components ?? {};
const logs = computed(() => data.value?.items ?? []);
const successRate = computed(() =>
  stats.value?.total_count
    ? `${Math.round((stats.value.success_count / stats.value.total_count) * 100)}%`
    : '',
);
const statusOptions = [
  { label: '全部', value: 'all' },
  { label: '成功', value: 'success' },
  { label: '失败', value: 'failure' },
];
</script>

<template>
  <div class="p-4">
    <!-- 统计卡片 -->
    <div class="grid grid-cols-1 md:grid-cols-3 gap-4 mb-6">
      <div
        class="bg-white dark:bg-gray-800 rounded-lg shadow p-4 border-l-4 border-blue-500 flex items-center justify-between"
      >
        <div>
          <span class="block text-gray-500 dark:text-gray-400 text-sm font-medium mb-1"
            >今日登录总数</span
          >
          <span class="text-2xl font-bold text-gray-800 dark:text-white">{{
            stats?.total_count
          }}</span>
        </div>
        <div
          class="w-10 h-10 rounded-full bg-blue-100 dark:bg-blue-900 flex items-center justify-center text-blue-500"
        >
          <i class="pi pi-sign-in text-lg"></i>
        </div>
      </div>
      <div
        class="bg-white dark:bg-gray-800 rounded-lg shadow p-4 border-l-4 border-green-500 flex items-center justify-between"
      >
        <div>
          <span class="block text-gray-500 dark:text-gray-400 text-sm font-medium mb-1"
            >登录成功率</span
          >
          <span class="text-2xl font-bold text-gray-800 dark:text-white">{{ successRate }}</span>
        </div>
        <div
          class="w-10 h-10 rounded-full bg-green-100 dark:bg-green-900 flex items-center justify-center text-green-500"
        >
          <i class="pi pi-check-circle text-lg"></i>
        </div>
      </div>
      <div
        class="bg-white dark:bg-gray-800 rounded-lg shadow p-4 border-l-4 border-red-500 flex items-center justify-between"
      >
        <div>
          <span class="block text-gray-500 dark:text-gray-400 text-sm font-medium mb-1"
            >今日异常/失败</span
          >
          <span class="text-2xl font-bold text-gray-800 dark:text-white">{{
            stats?.failure_count
          }}</span>
        </div>
        <div
          class="w-10 h-10 rounded-full bg-red-100 dark:bg-red-900 flex items-center justify-center text-red-500"
        >
          <i class="pi pi-exclamation-circle text-lg"></i>
        </div>
      </div>
    </div>

    <div class="bg-white dark:bg-gray-800 rounded-lg shadow">
      <!-- 工具栏 -->
      <div
        class="p-4 border-b border-gray-200 dark:border-gray-700 flex flex-col md:flex-row gap-4 justify-between items-center"
      >
        <div class="flex gap-2 w-full md:w-auto">
          <IconField iconPosition="left">
            <InputIcon class="pi pi-search" />
            <InputText
              v-model="searchContent"
              @keydown.enter.prevent="loadData"
              placeholder="搜索用户名/IP..."
              class="w-full md:w-64"
            />
          </IconField>
          <Select
            v-model="statusFilter"
            :options="statusOptions"
            optionLabel="label"
            optionValue="value"
            placeholder="状态"
            class="w-32"
          />
        </div>
        <div class="flex gap-2">
          <Button icon="pi pi-refresh" label="刷新" text @click="loadData" :loading="loading" />
          <Button
            icon="pi pi-download"
            label="导出"
            severity="secondary"
            text
            @click="exportLoginLogs(logs)"
            :disabled="!logs.length"
          />
        </div>
      </div>

      <!-- 数据表格 -->
      <p v-if="error || statsError" role="alert">{{ error || statsError }}</p>
      <DataTable
        :value="logs"
        :loading="loading"
        stripedRows
        paginator
        lazy
        :rows="pageSize"
        tableStyle="min-width: 60rem"
      >
        <template #paginatorcontainer>
          <div class="p-paginator-content">
            <FirstPageLink
              aria-label="首页"
              :disabled="loading || !trail.length"
              @click="loadData"
            />
            <PrevPageLink
              aria-label="上一页"
              :disabled="loading || !trail.length"
              @click="goPrevious"
            />
            <NextPageLink aria-label="下一页" :disabled="loading || next == null" @click="goNext" />
            <CurrentPageReport
              aria-live="polite"
              :template="`第 ${trail.length + 1} 页，共显示 ${logs.length} 条`"
            />
            <Select v-model="pageSize" :options="[10, 20, 50]" aria-label="每页条数" />
          </div>
        </template>
        <template #empty>
          <div class="text-center p-8 text-gray-500">暂无登录日志数据</div>
        </template>

        <Column field="id" header="ID" style="width: 8%"></Column>

        <Column field="username" header="用户" style="width: 20%">
          <template #body="slotProps">
            <div class="flex flex-col">
              <span class="font-medium text-gray-800 dark:text-gray-200">{{
                slotProps.data.username
              }}</span>
              <span class="text-xs text-gray-500">ID: {{ slotProps.data.user_id }}</span>
            </div>
          </template>
        </Column>

        <Column field="ip" header="登录IP" style="width: 18%">
          <template #body="slotProps">
            <div class="flex items-center gap-2">
              <i class="pi pi-globe text-gray-400"></i>
              <div>
                <div class="font-mono text-sm">{{ slotProps.data.ip }}</div>
              </div>
            </div>
          </template>
        </Column>

        <Column field="status" header="状态" style="width: 12%" align="center">
          <template #body="slotProps">
            <Tag
              :severity="slotProps.data.is_success ? 'success' : 'danger'"
              :value="slotProps.data.is_success ? '成功' : '失败'"
              :icon="slotProps.data.is_success ? 'pi pi-check' : 'pi pi-times'"
              rounded
            >
            </Tag>
          </template>
        </Column>

        <Column field="message" header="详情/原因" style="width: 22%">
          <template #body="slotProps">
            <span
              :class="{
                'text-red-500': !slotProps.data.is_success,
                'text-gray-600': slotProps.data.is_success,
              }"
            >
              {{
                slotProps.data.failure_reason ||
                (slotProps.data.is_success ? '登录成功' : '登录失败')
              }}
            </span>
            <div class="text-xs text-gray-400 mt-1" v-if="slotProps.data.user_agent">
              {{ slotProps.data.user_agent }}
            </div>
          </template>
        </Column>

        <Column field="loginTime" header="登录时间" style="width: 20%">
          <template #body="slotProps">
            {{ formatDate(slotProps.data.created_at) }}
          </template>
        </Column>
      </DataTable>
    </div>
  </div>
</template>

<style scoped>
/* Add any specific overrides here if Tailwind is not enough */
</style>
