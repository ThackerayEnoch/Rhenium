<template>
  <Dialog
    v-model:visible="visible"
    header="选择题目"
    :modal="true"
    :style="{ width: '80%' }"
    :breakpoints="{ '640px': '95vw' }"
  >
    <div id="functionArea">
      <div class="flex flex-wrap items-center gap-3 py-4">
        <span class="relative">
          <InputText
            placeholder="输入关键词"
            v-model="lineupKeyword"
            class="p-2 w-full max-w-64 rounded-md border border-gray-300"
            @keyup.enter="searchLineup"
          />
          <i
            class="pi pi-search absolute right-2 top-1/2 transform -translate-y-1/2 text-gray-400"
            role="button"
            tabindex="0"
            aria-label="搜索已选比赛题目"
            @click="searchLineup"
            @keydown.enter.prevent="searchLineup"
            @keydown.space.prevent="searchLineup"
          />
        </span>
        <button
          class="bg-blue-500 hover:bg-blue-600 text-white py-2 px-4 rounded shadow-md"
          @click="pickerVisible = true"
        >
          + 添加题目
        </button>
      </div>
    </div>
    <DataTable
      :value="lineupRows"
      class="mt-2"
      removableSort
      scrollable
      scrollHeight="400px"
      :table-style="{ minWidth: '45rem', tableLayout: 'fixed' }"
    >
      <Column field="problem_id" style="width: 5rem">
        <template #header><span class="flex-1 text-center font-bold">ID</span></template>
      </Column>
      <Column field="title">
        <template #header><span class="flex-1 text-center font-bold">标题</span></template>
        <template #body="{ data }"
          ><span class="break-words">{{ lineup.title(data.problem_id) }}</span></template
        >
      </Column>
      <Column style="width: 5.5rem">
        <template #header><span class="flex-1 text-center font-bold">题号</span></template>
        <template #body="{ data }">
          <InputNumber
            v-model="data.display_seq"
            aria-label="题号"
            showButtons
            buttonLayout="horizontal"
            variant="filled"
            :min="0"
            :max="problems.length - 1"
            :allow-empty="false"
            class="w-full"
            input-class="!w-full min-w-0"
          >
            <template #incrementicon><span class="pi pi-plus" /></template>
            <template #decrementicon><span class="pi pi-minus" /></template>
          </InputNumber>
        </template>
      </Column>
      <Column
        field="display_seq"
        class="text-center"
        style="width: 6rem; text-align: center"
        sortable
      >
        <template #header><span class="flex-1 text-center font-bold">实际显示题号</span></template>
        <template #body="{ data }"
          ><span
            class="flex-1 text-center"
            :class="{ 'text-red-600 font-bold': duplicateSequence(data.display_seq) }"
            >{{ sequenceLabel(data.display_seq) }}</span
          ></template
        >
      </Column>
      <Column header="时间限制 (ms)" style="width: 6.5rem">
        <template #body="{ data }">
          <InputNumber
            v-model="data.time_limit_ms"
            placeholder="继承"
            class="w-full"
            input-class="!w-full min-w-0"
            aria-label="时间限制 (ms)"
          />
        </template>
      </Column>
      <Column header="内存限制 (MiB)" style="width: 6.5rem">
        <template #body="{ data }">
          <InputNumber
            v-model="data.memory_limit_mb"
            placeholder="继承"
            class="w-full"
            input-class="!w-full min-w-0"
            aria-label="内存限制 (MiB)"
          />
        </template>
      </Column>
      <Column header="栈限制 (MiB)" style="width: 6.5rem">
        <template #body="{ data }">
          <InputNumber
            v-model="data.stack_limit_mb"
            placeholder="继承"
            class="w-full"
            input-class="!w-full min-w-0"
            aria-label="栈限制 (MiB)"
          />
        </template>
      </Column>
      <Column header="操作" style="width: 4rem">
        <template #body="{ data }">
          <button
            class="bg-red-500 text-white p-1 rounded flex items-center justify-center w-12 h-8 hover:bg-red-600"
            v-tooltip.top="'删除题目'"
            aria-label="删除题目"
            @click="lineup.remove(data.problem_id)"
          >
            <i class="fas fa-trash" />
          </button>
        </template>
      </Column>
    </DataTable>
    <p v-if="lineupError" role="alert">{{ lineupError }}</p>
    <Button label="保存" class="mt-4 w-full" @click="closeLineup" />
  </Dialog>
  <ContestProblemPicker
    v-model:visible="pickerVisible"
    :initial-selection="selected"
    @confirm="lineup.replaceSelection"
  />
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import Dialog from 'primevue/dialog';
import InputNumber from 'primevue/inputnumber';
import InputText from 'primevue/inputtext';
import vTooltip from 'primevue/tooltip';
import type { useContestLineup } from '@/features/admin/contestLineup';
import { sequenceLabel } from '../../contests/presentation';
import ContestProblemPicker from './ContestProblemPicker.vue';

const { lineup } = defineProps<{ lineup: ReturnType<typeof useContestLineup> }>();
const visible = defineModel<boolean>('visible', { required: true });
const { problems } = lineup;
const pickerVisible = ref(false);
const lineupKeyword = ref('');
const appliedLineupKeyword = ref('');
const lineupError = ref('');
const selected = computed(() =>
  problems.value.map(({ problem_id }) => ({ id: problem_id, title: lineup.title(problem_id) })),
);
const lineupRows = computed(() => {
  const query = appliedLineupKeyword.value;
  return problems.value.filter(({ problem_id }) =>
    `${problem_id} ${lineup.title(problem_id).toLocaleLowerCase()}`.includes(query),
  );
});

watch(visible, (open) => {
  if (open) {
    lineupError.value = '';
    void lineup.loadTitles();
  } else {
    pickerVisible.value = false;
  }
});

function duplicateSequence(sequence: number) {
  return problems.value.filter((item) => item.display_seq === sequence).length > 1;
}

function searchLineup() {
  appliedLineupKeyword.value = lineupKeyword.value.trim().toLocaleLowerCase();
}

function closeLineup() {
  lineupError.value = lineup.validate();
  if (!lineupError.value) visible.value = false;
}
</script>
