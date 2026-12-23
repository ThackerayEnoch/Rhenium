<script setup lang="ts">
import { computed } from 'vue';
import { RouterLink } from 'vue-router';
import Button from 'primevue/button';
import Card from 'primevue/card';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import Paginator from 'primevue/paginator';
import ToggleSwitch from 'primevue/toggleswitch';
import { useSubmissionCatalog, useSubmissionLanguages } from '@/features/submissions/catalog';
import type { Submission } from '@/features/submissions/api';
import { formatLanguageName } from '@/features/submissions/languageDisplay';
import { sequenceLabel } from '../contests/presentation';
import {
  formatLength,
  formatMemory,
  formatTimeAgo,
  statusClassMap,
  statusMap,
} from './presentation';

const { contestId } = defineProps<{ contestId?: number }>();

const {
  rows,
  contestSequence,
  loading,
  failed,
  cursor,
  first,
  mine,
  setMine,
  hasNext,
  hasPrevious,
  goFirst,
  goPrevious,
  goNext,
  reload,
} = useSubmissionCatalog(contestId);
const { languageName } = useSubmissionLanguages();

function problemLabel(row: Submission) {
  const sequence = contestId === undefined ? undefined : contestSequence.value.get(row.problem_id);
  const prefix =
    sequence === undefined
      ? row.problem_display_id?.trim() || String(row.problem_id)
      : sequenceLabel(sequence);
  return `${prefix} ${row.problem_title}`;
}

// Use the original PrimeVue controls with cursor callbacks in its paginator slot.
const { FirstPageLink, PrevPageLink, NextPageLink, CurrentPageReport } = Paginator.components ?? {};
const pageReport = computed(() => {
  const count = rows.value.length;
  if (!count || first.value === undefined) return `显示 ${count} 条`;
  return `显示 ${first.value + 1} 到 ${first.value + count} 条`;
});
</script>

<template>
  <div class="w-full h-full">
    <div class="w-full h-[75%] p-4 shadow-lg bg-white dark:bg-gray-800">
      <DataTable
        :value="rows"
        :loading="loading"
        data-key="submit_id"
        filterDisplay="menu"
        stripedRows
        paginator
        :rows="30"
        tableStyle="min-width: 60%"
        responsiveLayout="scroll"
        class="custom-font-size"
        size="small"
        lazy
      >
        <template #paginatorcontainer>
          <div class="p-paginator-content">
            <FirstPageLink aria-label="首页" :disabled="loading || !cursor" @click="goFirst" />
            <PrevPageLink
              aria-label="上一页"
              :disabled="loading || !hasPrevious"
              @click="goPrevious"
            />
            <NextPageLink aria-label="下一页" :disabled="loading || !hasNext" @click="goNext" />
            <CurrentPageReport aria-live="polite" :template="pageReport" />
          </div>
        </template>
        <template #empty>
          <Card
            v-if="!loading && !failed"
            class="mx-auto my-6 w-fit max-w-full border border-surface text-center"
          >
            <template #content>
              <div class="flex flex-col items-center gap-2">
                <span
                  class="grid h-12 w-12 place-items-center rounded-full bg-surface-100 text-primary dark:bg-surface-800"
                >
                  <i class="pi pi-inbox text-xl" aria-hidden="true"></i>
                </span>
                <h2 class="font-bold text-surface-900 dark:text-surface-0">暂无提交记录</h2>
                <p class="text-surface-600 dark:text-surface-300">
                  {{
                    contestId === undefined
                      ? '试试清除筛选条件，或从题目列表选择一道题提交。'
                      : '试试清除筛选条件，或在比赛题目中选择一道题提交。'
                  }}
                </p>
              </div>
            </template>
          </Card>
        </template>
        <template #header>
          <div class="flex flex-row space-x-4 items-center">
            <h1 class="text-2xl font-bold">评测状态</h1>
            <div class="flex items-center ml-10">
              <span>只显示自己</span>
              <ToggleSwitch
                :model-value="mine"
                aria-label="只显示自己"
                @update:model-value="setMine"
              />
            </div>
            <div class="flex-grow"></div>

            <Button
              icon="pi pi-refresh"
              class="p-button-outlined"
              aria-label="刷新评测记录"
              @click="reload()"
            />
          </div>
        </template>
        <Column field="submit_id" style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">Run ID</span>
          </template>
        </Column>
        <Column field="problem_id" style="min-width: 30%; text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">题目</span>
          </template>
          <template #body="slotProps">
            <RouterLink
              v-if="slotProps.data.contest_id == null"
              :to="{ name: 'Problem', params: { problemId: slotProps.data.problem_id } }"
              class="text-blue-400 hover:text-blue-600 truncate"
            >
              {{ problemLabel(slotProps.data) }}
            </RouterLink>
            <RouterLink
              v-else-if="contestId !== undefined && contestSequence.has(slotProps.data.problem_id)"
              :to="{
                name: 'ContestProblem',
                params: { contestId, seq: contestSequence.get(slotProps.data.problem_id) },
              }"
              class="text-blue-400 hover:text-blue-600 truncate"
              >{{ problemLabel(slotProps.data) }}</RouterLink
            >
            <span v-else>{{ problemLabel(slotProps.data) }}</span>
          </template>
        </Column>
        <Column
          field="status"
          :showFilterMatchModes="false"
          style="max-width: 10%; text-align: center"
        >
          <template #header>
            <span class="flex-1 text-center font-bold">状态</span>
          </template>
          <template #body="slotProps">
            <span
              :class="statusClassMap[slotProps.data.status]"
              class="p-2 px-4 text-base inline-block rounded"
            >
              {{ statusMap[slotProps.data.status] }}
            </span>
          </template>
        </Column>
        <Column field="time_ms" style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">运行时间</span>
          </template>
          <template #body="slotProps"> {{ slotProps.data.time_ms }}ms </template>
        </Column>
        <Column field="memory_kb" style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">运行内存</span>
          </template>
          <template #body="slotProps">
            <span>
              {{ formatMemory(slotProps.data.memory_kb) }}
            </span>
          </template>
        </Column>
        <Column field="code_bytes" style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">代码长度</span>
          </template>
          <template #body="slotProps">
            <span>
              {{ formatLength(slotProps.data.code_bytes) }}
            </span>
          </template>
        </Column>
        <Column field="language_id" style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">语言</span>
          </template>
          <template #body="slotProps">
            <RouterLink
              :to="{ name: 'Submission', params: { submissionId: slotProps.data.submit_id } }"
              class="text-blue-400 hover:text-blue-600 truncate"
            >
              {{
                formatLanguageName(
                  slotProps.data.language_name || languageName(slotProps.data.language_id),
                )
              }}
            </RouterLink>
          </template>
        </Column>
        <Column field="user_id" style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">用户</span>
          </template>
          <template #body="slotProps">
            <RouterLink
              :to="{ name: 'User', params: { userId: slotProps.data.user_id } }"
              class="text-blue-400 hover:text-blue-600 truncate"
            >
              {{ slotProps.data.nickname || slotProps.data.username }}
            </RouterLink>
          </template>
        </Column>

        <Column field="created_at" style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">提交时间</span>
          </template>
          <template #body="slotProps">
            <span>
              {{ formatTimeAgo(slotProps.data.created_at) }}
            </span>
          </template>
        </Column>
      </DataTable>
    </div>
  </div>
</template>

<style scoped>
.custom-font-size {
  font-size: 0.875rem;
}

.truncate {
  display: block;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.status-column {
  max-width: 5%;
}

.re-color {
  background-color: #9c3dcd;
}

.tle-color {
  background-color: #052242;
}
</style>
