<template>
  <div class="bg-white dark:bg-gray-800 mt-1 ml-2 mr-2 p-4 rounded-none shadow-md font-sans">
    <div id="functionArea">
      <div class="p-4 space-x-4 flex items-center">
        <h2 class="text-2xl font-bold text-blue-500">比赛列表</h2>
        <span class="text-sm">只显示我的比赛</span>
        <ToggleSwitch
          v-model="scopeMine"
          v-tooltip.top="'只显示自己创建或协助管理的比赛'"
          aria-label="只显示自己创建或协助管理的比赛"
        />
      </div>
      <div class="flex items-center space-x-5 p-4">
        <RouterLink
          v-if="canCreate"
          :to="{ name: 'NewContest' }"
          class="bg-blue-500 hover:bg-blue-600 text-white py-2 px-4 rounded shadow-md"
        >
          + 创建
        </RouterLink>
        <span class="relative">
          <InputText
            v-model="keyword"
            placeholder="输入关键词"
            class="p-2 w-64 rounded-md border border-gray-300"
            @keyup.enter="search"
          />
          <i
            class="pi pi-search absolute right-2 top-1/2 transform -translate-y-1/2 text-gray-400 cursor-pointer"
            role="button"
            tabindex="0"
            aria-label="搜索比赛"
            @click="search"
            @keydown.enter.prevent="search"
            @keydown.space.prevent="search"
          />
        </span>
      </div>
    </div>
    <p v-if="rows.error.value || action.error.value" role="alert">
      {{ rows.error.value || action.error.value }}
    </p>
    <Button v-if="rows.error.value" label="重试" @click="rows.load" />
    <ConfirmDialog />
    <DataTable
      :value="rows.data.value?.items ?? []"
      stripedRows
      size="large"
      :paginator="true"
      :rows="pageSize"
      lazy
      :first="(page - 1) * pageSize"
      :loading="rows.loading.value"
      :totalRecords="rows.data.value?.total ?? 0"
      @page="setPage($event.page + 1)"
      tableClass="text-sm p-4"
    >
      <Column field="id" style="text-align: center">
        <template #header><span class="flex-1 text-center font-bold">ID</span></template>
      </Column>
      <Column field="title" style="text-align: center; min-width: 30%">
        <template #header><span class="flex-1 text-center font-bold">标题</span></template>
        <template #body="{ data }">
          <RouterLink :to="{ name: 'Contest', params: { contestId: data.id } }">{{
            data.title
          }}</RouterLink>
        </template>
      </Column>
      <Column field="access_mode" style="text-align: center; min-width: 9%">
        <template #header><span class="flex-1 text-center font-bold">权限</span></template>
        <template #body="{ data }">
          <span
            v-if="data.access_mode === 'public'"
            class="bg-green-100 text-green-800 text-sm font-semibold mr-2 px-2.5 py-2 rounded"
            >公开</span
          >
          <span
            v-else-if="data.access_mode === 'private'"
            class="bg-red-100 text-red-800 text-sm font-semibold mr-2 px-2.5 py-2 rounded"
            >私有</span
          >
          <span
            v-else
            class="bg-yellow-100 text-yellow-800 text-sm font-semibold mr-2 px-2.5 py-2 rounded"
            >保护</span
          >
        </template>
      </Column>
      <Column field="is_visible" style="text-align: center; min-width: auto">
        <template #header><span class="flex-1 text-center font-bold">是否可见</span></template>
        <template #body="{ data }">
          <div class="flex items-center justify-center">
            <CustomToggleButton
              class="text-xs"
              :model-value="data.is_visible"
              true-label="是"
              false-label="否"
              :disabled="!data.can_edit_core || action.busy.value"
              :aria-pressed="data.is_visible"
              aria-label="修改比赛可见性"
              @change="confirmVisibility(data, !data.is_visible)"
            />
          </div>
        </template>
      </Column>
      <Column field="start_time" style="text-align: center">
        <template #header><span class="flex-1 text-center font-bold">开始时间</span></template>
        <template #body="{ data }"><span>{{ formatContestTime(data.start_time) }}</span></template>
      </Column>
      <Column field="end_time" style="text-align: center">
        <template #header><span class="flex-1 text-center font-bold">结束时间</span></template>
        <template #body="{ data }"><span>{{ formatContestTime(data.end_time) }}</span></template>
      </Column>
      <Column field="creator_nickname" style="text-align: center">
        <template #header><span class="flex-1 text-center font-bold">创建人</span></template>
        <template #body="{ data }">
          <span>{{ data.creator_nickname?.trim() || data.creator_username?.trim() || '—' }}</span>
        </template>
      </Column>
      <Column>
        <template #header><span class="flex-1 text-center font-bold">操作</span></template>
        <template #body="{ data }">
          <div class="flex space-x-2 justify-center">
            <RouterLink
              v-if="canWrite && data.can_manage"
              :to="{ name: 'EditContest', params: { contestId: data.id } }"
              class="bg-blue-500 text-white p-2 rounded flex items-center justify-center w-14 h-9 hover:bg-blue-600"
              v-tooltip.top="'编辑比赛'"
              aria-label="编辑比赛"
              ><i class="fas fa-edit"
            /></RouterLink>
            <RouterLink
              v-if="canCreate && data.can_edit_core"
              :to="{ name: 'NewContest', query: { copy: data.id } }"
              class="bg-green-500 text-white p-2 rounded flex items-center justify-center w-14 h-9 hover:bg-green-600"
              v-tooltip.top="'复制比赛'"
              aria-label="复制比赛"
              ><i class="fas fa-copy"
            /></RouterLink>
            <RouterLink
              v-if="data.can_manage || canViewAll"
              :to="{ name: 'ContestStats', params: { contestId: data.id } }"
              class="bg-purple-500 text-white p-2 rounded flex items-center justify-center w-14 h-9 hover:bg-purple-600"
              v-tooltip.top="'查看统计信息'"
              aria-label="查看统计信息"
              ><i class="fas fa-chart-bar"
            /></RouterLink>
          </div>
        </template>
      </Column>
    </DataTable>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue';
import { RouterLink } from 'vue-router';
import Button from 'primevue/button';
import Column from 'primevue/column';
import ConfirmDialog from 'primevue/confirmdialog';
import DataTable from 'primevue/datatable';
import InputText from 'primevue/inputtext';
import CustomToggleButton from '../user/CustomToggleButton.vue';
import { formatContestTime } from '../../contests/presentation';
import ToggleSwitch from 'primevue/toggleswitch';
import vTooltip from 'primevue/tooltip';
import { useConfirm } from 'primevue/useconfirm';
import { useAdminContestList } from '@/features/admin/contests';
import type { AdminContest } from '@/features/admin/contestApi';

const {
  canCreate,
  canViewAll,
  canWrite,
  scope,
  keyword,
  page,
  pageSize,
  rows,
  action,
  search,
  setPage,
  toggleVisibility,
} = useAdminContestList();
const scopeMine = computed({
  get: () => scope.value === 'mine',
  set: (mine: boolean) => {
    scope.value = mine ? 'mine' : 'all';
  },
});
const confirm = useConfirm();

function confirmVisibility(row: AdminContest, value: boolean) {
  if (value === row.is_visible) return;
  confirm.require({
    message: `将「${row.title}」设为${value ? '可见' : '不可见'}？`,
    header: '确认修改可见性',
    acceptLabel: '确认',
    rejectLabel: '取消',
    accept: () => void toggleVisibility(row, value),
  });
}
</script>
