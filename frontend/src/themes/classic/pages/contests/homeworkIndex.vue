<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { RouterLink } from 'vue-router';
import Select from 'primevue/select';
import InputGroup from 'primevue/inputgroup';
import InputGroupAddon from 'primevue/inputgroupaddon';
import InputText from 'primevue/inputtext';
import Button from 'primevue/button';
import DataTable, { type DataTablePageEvent } from 'primevue/datatable';
import Column from 'primevue/column';
import ProgressBar from 'primevue/progressbar';
import { useContestHall, contestPageSize } from '@/features/contests/hall';
import type { ContestRow } from '@/features/contests/api';
import {
  accessClass,
  accessLabel,
  completionColor,
  completionPercentage,
  contestTime,
  formatDate,
  phaseLabel,
  useDisplayClock,
} from './presentation';

const { data, loading, failure, reload, keyword, memberFilter, page, navigate } = useContestHall();
const rows = computed(() => data.value?.items ?? []);
const HomeworkTypeOptions = [
  { label: '全部', value: 'all' },
  { label: '仅自己', value: 'own' },
];
const now = useDisplayClock();
const receivedAt = ref(Date.now());
watch(data, () => {
  receivedAt.value = Date.now();
});
const rowPhase = (row: ContestRow) =>
  phaseLabel(row, contestTime(row, now.value, receivedAt.value));
const search = () => navigate(1, true);
const onPage = (event: DataTablePageEvent) => navigate(event.page + 1);
</script>

<template>
  <div class="w-full h-full">
    <div class="w-full h-[25%] p-4 shadow-lg bg-white dark:bg-gray-800 mb-4">
      <div class="flex items-center space-x-2">
        <Select
          class="w-25"
          v-model="memberFilter"
          :options="HomeworkTypeOptions"
          optionLabel="label"
          optionValue="value"
          placeholder="筛选..."
          @change="search"
        />
        <InputGroup style="max-width: 50%">
          <InputText v-model="keyword" placeholder="请输入比赛名" @keyup.enter="search" />
          <InputGroupAddon style="margin: 0; padding: 0; border-radius: 0">
            <Button
              icon="pi pi-search"
              @click="search"
              severity="secondary"
              style="border-radius: 0"
              variant="text"
            />
          </InputGroupAddon>
        </InputGroup>
      </div>
    </div>
    <div class="w-full h-[75%] p-4 shadow-lg bg-white dark:bg-gray-800">
      <p v-if="failure" role="alert">
        {{ failure.message }} <Button label="重试" text @click="reload()" />
      </p>
      <DataTable
        :value="rows"
        stripedRows
        paginator
        :rows="contestPageSize"
        tableStyle="min-width: 60%"
        responsiveLayout="scroll"
        size="large"
        :totalRecords="data?.total ?? 0"
        :loading="loading"
        lazy
        :first="(page - 1) * contestPageSize"
        @page="onPage"
      >
        <template #empty><span v-if="!loading && !failure">暂无比赛</span></template>
        <Column field="id" style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">编号</span>
          </template>
        </Column>
        <Column field="title" style="min-width: 35%">
          <template #header>
            <span class="flex-1 font-bold">标题</span>
          </template>
          <template #body="slotProps">
            <RouterLink
              :to="{ name: 'Contest', params: { contestId: slotProps.data.id } }"
              class="text-blue-400 hover:text-blue-600 truncate"
            >
              {{ slotProps.data.title }}
            </RouterLink>
          </template>
        </Column>
        <Column field="problem_count" style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">题目数</span>
          </template>
        </Column>
        <Column style="text-align: center; min-width: 12%">
          <template #header>
            <span class="flex-1 text-center font-bold">完成进度</span>
          </template>
          <template #body="slotProps">
            <ProgressBar
              :value="completionPercentage(slotProps.data)"
              :class="completionColor(completionPercentage(slotProps.data))"
              aria-label="完成进度"
            />
          </template>
        </Column>
        <Column field="startTime" style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">开始时间</span>
          </template>
          <template #body="slotProps">
            <span class="text-sm">{{ formatDate(slotProps.data.start_time) }}</span>
          </template>
        </Column>
        <Column field="endTime" style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">结束时间</span>
          </template>
          <template #body="slotProps">
            <span class="text-sm">{{ formatDate(slotProps.data.end_time) }}</span>
          </template>
        </Column>
        <Column field="status" style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">状态</span>
          </template>
          <template #body="slotProps">
            <span
              :class="rowPhase(slotProps.data).color"
              class="p-2 text-sm inline-block rounded"
              >{{ rowPhase(slotProps.data).text }}</span
            >
          </template>
        </Column>
        <Column style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">开放</span>
          </template>
          <template #body="slotProps">
            <span
              :class="accessClass[slotProps.data.access_mode as ContestRow['access_mode']]"
              class="p-2 text-base"
            >
              {{ accessLabel[slotProps.data.access_mode as ContestRow['access_mode']] }}
            </span>
          </template>
        </Column>
        <Column style="text-align: center" class="text-sm">
          <template #header>
            <span class="flex-1 text-center text-base font-bold">作者</span>
          </template>
          <template #body="{ data }">{{ data.creator_nickname || data.creator_username }}</template>
        </Column>
      </DataTable>
    </div>
  </div>
</template>
<style scoped>
.progress-20 ::v-deep(.p-progressbar-value) {
  background-color: #f56c6c !important;
}

.progress-40 ::v-deep(.p-progressbar-value) {
  background-color: #e6a23c !important;
}

.progress-60 ::v-deep(.p-progressbar-value) {
  background-color: #1989fa !important;
}

.progress-80 ::v-deep(.p-progressbar-value) {
  background-color: #10b981 !important;
}
</style>
