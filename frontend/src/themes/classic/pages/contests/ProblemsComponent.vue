<script setup lang="ts">
import { useApiClient } from '@/api/client';
import { computed, watch } from 'vue';
import { RouterLink } from 'vue-router';
import DataTable from 'primevue/datatable';
import Column from 'primevue/column';
import Button from 'primevue/button';
import Tag from 'primevue/tag';
import { getLineup, type ContestLineupEntry } from '@/features/contests/api';
import { useContestResource } from '@/features/contests/resource';
import { attemptStatusTag } from '../../shared/attemptStatus';
import { sequenceLabel } from './presentation';

const client = useApiClient();
const { contestId } = defineProps<{ contestId: number }>();
const emit = defineEmits<{ inspect: [problem?: ContestLineupEntry] }>();
const {
  data: problems,
  loading,
  failure,
  reload,
} = useContestResource(
  computed(() => contestId),
  () => getLineup(contestId, client),
);

watch(problems, (rows) => emit('inspect', rows?.[0]), { immediate: true });

function inspectRow(event: Event) {
  if (!(event.target instanceof Element)) return;
  const row = event.target.closest('tbody > tr');
  if (!(row instanceof HTMLTableRowElement)) return;
  const problem = problems.value?.[row.sectionRowIndex];
  if (problem) emit('inspect', problem);
}
</script>

<template>
  <div>
    <Button v-if="failure" label="重试" text @click="reload()" />
    <DataTable
      :value="problems ?? []"
      :loading="loading"
      stripedRows
      size="large"
      tableStyle="min-width: 50rem"
      :rows="30"
      lazy
      @mouseover="inspectRow"
      @click="inspectRow"
      @focusin="inspectRow"
    >
      <Column field="status" style="text-align: center">
        <template #header>
          <span class="flex-1 text-center font-bold">状态</span>
        </template>
        <template #body="slotProps">
          <div class="flex-1 text-center font-bold">
            <Tag
              v-if="slotProps.data.user_status != null"
              v-bind="attemptStatusTag(slotProps.data.user_status)"
            />
          </div>
        </template>
      </Column>
      <Column field="displayId" style="text-align: center">
        <template #header>
          <span class="flex-1 text-center font-bold">编号</span>
        </template>
        <template #body="slotProps">
          <span>{{ sequenceLabel(slotProps.data.display_seq) }}</span>
        </template>
      </Column>
      <Column field="title" style="text-align: center">
        <template #header>
          <span class="flex-1 text-center font-bold">标题</span>
        </template>
        <template #body="slotProps">
          <router-link
            :to="{ name: 'ContestProblem', params: { contestId, seq: slotProps.data.display_seq } }"
            class="text-blue-400 hover:text-blue-600 truncate"
          >
            {{ slotProps.data.title }}
          </router-link>
        </template>
      </Column>
      <Column field="tag" style="text-align: center">
        <template #header>
          <span class="flex-1 text-center font-bold">类型</span>
        </template>
        <template #body>
          <span>ACM</span>
        </template>
      </Column>
      <Column field="submission_count" style="text-align: center">
        <template #header>
          <span class="flex-1 text-center font-bold">总提交</span>
        </template>
      </Column>
      <Column field="ac_count" style="text-align: center">
        <template #header>
          <span class="flex-1 text-center font-bold">通过次数</span>
        </template>
      </Column>
      <Column field="rate" style="text-align: center">
        <template #header>
          <span class="flex-1 text-center font-bold">通过率</span>
        </template>
        <template #body="slotProps">
          <span v-if="slotProps.data.submission_count != 0"
            >{{
              parseFloat(
                ((slotProps.data.ac_count / slotProps.data.submission_count) * 100).toFixed(2),
              )
            }}%</span
          >
          <span v-else> </span>
        </template>
      </Column>
    </DataTable>
  </div>
</template>
