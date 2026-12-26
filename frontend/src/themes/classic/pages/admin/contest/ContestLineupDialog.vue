<template>
  <Dialog
    v-model:visible="visible"
    header="选择题目"
    :modal="true"
    :draggable="false"
    :style="{ width: '74rem', maxWidth: '94vw' }"
    :breakpoints="{ '640px': '96vw' }"
    :close-button-props="{ 'aria-label': '关闭' }"
  >
    <div id="functionArea" class="flex flex-wrap items-center justify-between gap-3 pb-4">
      <div class="flex flex-wrap items-center gap-3">
        <span class="relative">
          <InputText
            placeholder="搜索已选题目 ID 或标题"
            v-model="lineupKeyword"
            class="w-64 max-w-full pr-8"
            size="small"
            @keyup.enter="searchLineup"
          />
          <i
            class="pi pi-search absolute right-2.5 top-1/2 -translate-y-1/2 cursor-pointer text-muted-color"
            role="button"
            tabindex="0"
            aria-label="搜索已选比赛题目"
            @click="searchLineup"
            @keydown.enter.prevent="searchLineup"
            @keydown.space.prevent="searchLineup"
          />
        </span>
        <Button type="button" label="+ 添加题目" size="small" @click="openPicker" />
      </div>
      <Tag
        :value="`已选 ${problems.length} / 52 题`"
        severity="secondary"
        class="!text-xs tabular-nums"
      />
    </div>

    <DataTable
      v-if="visible"
      :value="lineupRows"
      dataKey="problem_id"
      class="mt-1"
      removableSort
      scrollable
      scrollHeight="420px"
      size="small"
      :table-style="{ minWidth: '60rem', tableLayout: 'fixed' }"
    >
      <template #empty>
        <div class="py-8 text-center text-sm text-muted-color">
          尚未添加题目，请点击“+ 添加题目”选择赛题。
        </div>
      </template>

      <Column field="problem_id" style="width: 5.5rem">
        <template #header><span class="flex-1 text-center font-bold">ID</span></template>
        <template #body="{ data }">
          <span class="block text-center font-mono text-sm tabular-nums">{{
            data.problem_id
          }}</span>
        </template>
      </Column>

      <Column field="title">
        <template #header><span class="flex-1 text-center font-bold">标题</span></template>
        <template #body="{ data }">
          <span class="break-words text-sm text-color">{{ lineup.title(data.problem_id) }}</span>
        </template>
      </Column>

      <Column style="width: 10.5rem">
        <template #header><span class="flex-1 text-center font-bold">题号</span></template>
        <template #body="{ data }">
          <InputNumber
            v-model="data.display_seq"
            aria-label="题号"
            showButtons
            buttonLayout="horizontal"
            :min="0"
            :max="Math.max(0, problems.length - 1)"
            :allow-empty="false"
            size="small"
            class="w-full"
            :pt="seqInputPt"
          >
            <template #incrementicon><span class="pi pi-plus text-xs" /></template>
            <template #decrementicon><span class="pi pi-minus text-xs" /></template>
          </InputNumber>
        </template>
      </Column>

      <Column
        field="display_seq"
        class="text-center"
        style="width: 8.5rem; text-align: center"
        sortable
      >
        <template #header><span class="flex-1 text-center font-bold">实际显示题号</span></template>
        <template #body="{ data }">
          <Tag
            :value="sequenceLabel(data.display_seq)"
            :severity="duplicateSequences.has(data.display_seq) ? 'danger' : 'info'"
            class="min-w-[2.5rem] justify-center !font-mono !text-sm !font-semibold"
          />
        </template>
      </Column>

      <Column header="时间限制 (ms)" style="width: 7.5rem">
        <template #body="{ data }">
          <InputNumber
            v-model="data.time_limit_ms"
            placeholder="继承"
            size="small"
            class="w-full"
            :pt="limitInputPt"
            aria-label="时间限制 (ms)"
          />
        </template>
      </Column>

      <Column header="内存限制 (MiB)" style="width: 7.5rem">
        <template #body="{ data }">
          <InputNumber
            v-model="data.memory_limit_mb"
            placeholder="继承"
            size="small"
            class="w-full"
            :pt="limitInputPt"
            aria-label="内存限制 (MiB)"
          />
        </template>
      </Column>

      <Column header="栈限制 (MiB)" style="width: 7.5rem">
        <template #body="{ data }">
          <InputNumber
            v-model="data.stack_limit_mb"
            placeholder="继承"
            size="small"
            class="w-full"
            :pt="limitInputPt"
            aria-label="栈限制 (MiB)"
          />
        </template>
      </Column>

      <Column header="操作" style="width: 4.5rem">
        <template #body="{ data }">
          <div class="flex justify-center">
            <Button
              type="button"
              icon="pi pi-trash"
              severity="danger"
              text
              rounded
              size="small"
              v-tooltip.top="'删除题目'"
              aria-label="删除题目"
              @click="lineup.remove(data.problem_id)"
            />
          </div>
        </template>
      </Column>
    </DataTable>

    <div
      class="mt-4 flex items-center justify-end gap-2 border-t border-surface-200 pt-3 dark:border-surface-800"
    >
      <Button
        type="button"
        label="保存"
        icon="pi pi-check"
        class="w-full sm:w-auto sm:min-w-32"
        @click="closeLineup"
      />
    </div>
  </Dialog>

  <ContestProblemPicker
    v-if="pickerMounted"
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
import Tag from 'primevue/tag';
import vTooltip from 'primevue/tooltip';
import { useNotify } from '@/shared/notify';
import type { useContestLineup } from '@/features/admin/contestLineup';
import { sequenceLabel } from '../../contests/presentation';
import ContestProblemPicker from './ContestProblemPicker.vue';

const { lineup } = defineProps<{ lineup: ReturnType<typeof useContestLineup> }>();
const visible = defineModel<boolean>('visible', { required: true });
const { problems } = lineup;
const pickerMounted = ref(false);
const pickerVisible = ref(false);
const lineupKeyword = ref('');
const appliedLineupKeyword = ref('');
const notify = useNotify();

const seqInputPt = {
  root: { class: 'w-full' },
  pcInputText: {
    root: {
      class: '!w-full !min-w-[3rem] !px-1.5 !text-center tabular-nums font-semibold',
    },
  },
  incrementButton: { class: '!w-8 !shrink-0 !px-0' },
  decrementButton: { class: '!w-8 !shrink-0 !px-0' },
};

const limitInputPt = {
  root: { class: 'w-full' },
  pcInputText: {
    root: { class: '!w-full !min-w-0 !px-2 tabular-nums' },
  },
};

const selected = computed(() =>
  problems.value.map(({ problem_id }) => ({ id: problem_id, title: lineup.title(problem_id) })),
);

const lineupRows = computed(() => {
  const query = appliedLineupKeyword.value;
  if (!query) return problems.value;
  return problems.value.filter(({ problem_id }) =>
    `${problem_id} ${lineup.title(problem_id).toLocaleLowerCase()}`.includes(query),
  );
});

const duplicateSequences = computed(() => {
  const seen = new Set<number>();
  const duplicates = new Set<number>();
  for (const item of problems.value) {
    if (seen.has(item.display_seq)) duplicates.add(item.display_seq);
    else seen.add(item.display_seq);
  }
  return duplicates;
});

watch(visible, (open) => {
  if (open) {
    void lineup.loadTitles();
  } else {
    pickerVisible.value = false;
  }
});

function openPicker() {
  pickerMounted.value = true;
  pickerVisible.value = true;
}

function searchLineup() {
  appliedLineupKeyword.value = lineupKeyword.value.trim().toLocaleLowerCase();
}

function closeLineup() {
  const error = lineup.validate();
  if (error) notify.error(error);
  else visible.value = false;
}
</script>
