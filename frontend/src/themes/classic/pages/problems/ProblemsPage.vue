<script setup lang="ts">
import { computed, ref } from 'vue';
import { RouterLink } from 'vue-router';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable, { type DataTablePageEvent } from 'primevue/datatable';
import InputGroup from 'primevue/inputgroup';
import InputGroupAddon from 'primevue/inputgroupaddon';
import InputText from 'primevue/inputtext';
import ProgressBar from 'primevue/progressbar';
import Tag from 'primevue/tag';
import { acceptancePercentage, tagColor, useProblemCatalog } from '@/features/problems/catalog';
import { PROBLEM_PAGE_SIZE } from '@/features/problems/state';
import EmptyState from '@/shared/EmptyState.vue';
import LoadingState from '@/shared/LoadingState.vue';
import { attemptStatusTag, verdictColors } from '../../shared/attemptStatus';

const {
  rows,
  tags,
  total,
  loading,
  failed,
  randomLoading,
  draftKeyword,
  query,
  page,
  loadProblems,
  search,
  selectTag,
  goToPage,
  randomProblem,
} = useProblemCatalog();

const selectedId = ref<number>();
const selectedProblem = computed(() => rows.value.find((row) => row.id === selectedId.value));
const verdictFields = [
  ['AC', 'ac_count', 'bg-[#10b981] text-white'],
  ['WA', 'wa_count', 'bg-[#f56c6c] text-white'],
  ['TLE', 'tle_count', 'bg-black text-white'],
  ['MLE', 'mle_count', 'bg-black text-white'],
  ['RE', 're_count', 'bg-[#9c3dcd] text-white'],
  ['CE', 'ce_count', 'bg-[#eab308] text-gray-900'],
] as const;

const verdicts = computed(() => {
  const row = selectedProblem.value;
  return verdictFields.map(([label, field, badgeClass]) => {
    const percentage =
      row && row.submission_count > 0 ? ((row[field] ?? 0) / row.submission_count) * 100 : 0;
    return {
      label,
      badgeClass,
      percentage,
      text: `${percentage.toFixed(2)}%`,
      showValue: percentage >= 20,
    };
  });
});

function selectRow(event: MouseEvent) {
  if (!(event.target instanceof Element)) return;
  const row = event.target.closest('tbody > tr');
  if (row instanceof HTMLTableRowElement) selectedId.value = rows.value[row.sectionRowIndex]?.id;
}

function onPage(event: DataTablePageEvent) {
  goToPage(event.page + 1);
  window.scrollTo({ top: 0, left: 0, behavior: 'smooth' });
}
</script>

<template>
  <div class="w-full h-full flex max-[767px]:flex-col" aria-label="题库">
    <!-- Left Container -->
    <div class="w-[75%] h-full flex flex-col max-[767px]:w-full">
      <!-- Search Area -->
      <!-- Search Area -->
      <div class="w-full p-4 mb-4 shadow-lg bg-white dark:bg-gray-800">
        <!-- Search Area -->
        <div class="flex justify-between items-center mb-4 max-[767px]:flex-wrap max-[767px]:gap-2">
          <h1 class="text-2xl font-bold">题目列表</h1>
          <InputGroup style="max-width: 75%" class="max-[767px]:w-full max-[767px]:!max-w-full">
            <InputText
              placeholder="题目名"
              aria-label="题目名"
              @keyup.enter="search"
              v-model="draftKeyword"
              style="border-radius: 0"
            />
            <InputGroupAddon style="margin: 0; padding: 0; border-radius: 0">
              <Button
                icon="pi pi-search"
                aria-label="搜索题目"
                @click="search"
                severity="secondary"
                style="border-radius: 0"
                variant="text"
              />
            </InputGroupAddon>
          </InputGroup>
          <Button icon="pi pi-sync" aria-label="刷新题目" @click="loadProblems" rounded />
          <Button
            icon="fa-solid fa-shuffle"
            @click="randomProblem"
            label="随机一题"
            :disabled="randomLoading"
          />
        </div>
      </div>
      <div class="w-full h-[75%] p-4 shadow-lg bg-white dark:bg-gray-800" aria-live="polite">
        <LoadingState v-if="loading && !rows.length" />
        <div
          v-else-if="failed"
          class="flex flex-col items-center justify-center gap-3"
          role="alert"
        >
          <p>题目列表暂时无法加载。</p>
          <Button label="重试" severity="secondary" @click="loadProblems" />
        </div>
        <!-- DataTable with PrimeVue -->
        <DataTable
          v-else
          :value="rows"
          stripedRows
          paginator
          :rows="PROBLEM_PAGE_SIZE"
          tableStyle="min-width: 60%"
          responsiveLayout="scroll"
          size="large"
          :totalRecords="total"
          lazy
          :first="(page - 1) * PROBLEM_PAGE_SIZE"
          :loading="loading"
          @page="onPage"
          @mouseover="selectRow"
        >
          <template #loading>
            <LoadingState />
          </template>
          <template #empty>
            <EmptyState title="暂无题目" description="当前筛选条件下没有可显示的题目。" />
          </template>

          <Column header="状态" style="width: 5%">
            <template #body="slotProps">
              <div class="flex-1 text-center font-bold">
                <Tag
                  v-if="slotProps.data.user_status != null"
                  v-bind="attemptStatusTag(slotProps.data.user_status)"
                />
              </div>
            </template>
          </Column>
          <!-- ID Column -->
          <Column field="display_id" header="题目ID" style="width: 8%">
            <template #body="{ data }">{{ data.display_id ?? data.id }}</template>
          </Column>

          <!-- Title Column -->
          <Column field="title" header="题目名称">
            <template #body="slotProps">
              <router-link
                :to="`/problems/${slotProps.data.id}`"
                @focus="selectedId = slotProps.data.id"
              >
                {{ slotProps.data.title }}
              </router-link>
            </template>
          </Column>

          <Column field="tags" header="题目标签">
            <template #body="slotProps">
              <div class="flex overflow-x-hidden gap-1 max-w-[250px]">
                <template v-for="tag in slotProps.data.tags" :key="tag.id">
                  <span
                    :style="{ backgroundColor: tagColor(tag) }"
                    class="text-sm font-bold rounded px-2 py-1 text-white shadow-sm whitespace-nowrap"
                  >
                    {{ tag.name }}
                  </span>
                </template>
              </div>
            </template>
          </Column>

          <Column field="submission_count" header="总提交" style="width: 8%">
            <template #body="slotProps">
              {{ slotProps.data.submission_count }}
            </template>
          </Column>
          <Column field="ac_count" header="通过次数" style="width: 9%">
            <template #body="slotProps">
              {{ slotProps.data.ac_count }}
            </template>
          </Column>
          <!-- Accuracy Column -->
          <Column field="accuracy" header="通过率" style="width: 7%">
            <template #body="slotProps">
              <span v-if="slotProps.data.submission_count > 0">
                {{ acceptancePercentage(slotProps.data) }}%
              </span>
            </template>
          </Column>
        </DataTable>
      </div>
    </div>
    <div
      class="fixed top-22 right-10 w-[22%] flex flex-col max-h-[calc(100vh-5.5rem)] overflow-y-auto max-[767px]:static max-[767px]:max-h-none max-[767px]:w-full"
      aria-label="题目统计和标签"
    >
      <!-- 原统计卡片保持原有结构 -->
      <div class="card p-4 mb-4 bg-white dark:bg-gray-800 shadow-md">
        <h2 class="text-xl font-bold text-center mb-4">
          {{ selectedProblem?.title ?? '请点击或悬停鼠标至问题行查看提交状态' }}
        </h2>
        <div class="flex flex-col space-y-4">
          <div
            v-for="verdict in verdicts"
            :key="verdict.label"
            class="flex items-center justify-between"
          >
            <Tag v-bind="attemptStatusTag(verdict.label)" class="mr-2 w-12 shrink-0 text-center" />
            <div class="relative w-full">
              <ProgressBar
                :value="verdict.percentage"
                :show-value="verdict.showValue"
                :aria-label="`${verdict.label} 占比`"
                :aria-valuetext="verdict.text"
                :style="{ '--verdict-color': verdictColors[verdict.label] }"
                class="verdict-progress"
              >
                <span
                  class="text-xs tabular-nums"
                  :class="
                    ['AC', 'WA', 'CE'].includes(verdict.label) ? 'text-gray-900' : 'text-white'
                  "
                  >{{ verdict.text }}</span
                >
              </ProgressBar>
              <div
                v-if="!verdict.showValue"
                aria-hidden="true"
                class="absolute inset-0 grid place-items-center"
                style="pointer-events: none"
              >
                <span
                  class="rounded px-1 text-xs font-semibold tabular-nums"
                  :class="verdict.badgeClass"
                >
                  {{ verdict.text }}
                </span>
              </div>
            </div>
          </div>
        </div>
      </div>
      <!-- 自适应标签展示区域 -->
      <div class="card mt-0 mb-4 p-4 bg-white dark:bg-gray-800 shadow-md">
        <h3 class="text-lg font-semibold mb-3 text-gray-700 dark:text-gray-200">当前题目标签</h3>
        <div class="flex flex-wrap gap-2">
          <template v-for="tag in selectedProblem?.tags" :key="tag.id">
            <span
              :style="{ backgroundColor: tagColor(tag) }"
              class="inline-flex items-center text-sm font-bold rounded px-3 py-1 text-white shadow-sm max-w-full truncate"
            >
              {{ tag.name }}
            </span>
          </template>
        </div>
      </div>

      <!-- 标签卡片新结构 -->
      <div class="card mt-0 mb-4 p-4 bg-white dark:bg-gray-800 shadow-md">
        <h3 class="text-lg font-semibold mb-3 text-gray-700 dark:text-gray-200">全部标签</h3>
        <div class="flex flex-wrap gap-2">
          <template v-for="tag in tags" :key="tag.id">
            <span
              role="button"
              tabindex="0"
              :aria-pressed="query.tag_id === tag.id"
              :class="{
                'ring-2 ring-blue-600 ring-offset-2 dark:ring-blue-400': query.tag_id === tag.id,
              }"
              @click="selectTag(tag.id)"
              @keydown.enter.prevent="selectTag(tag.id)"
              @keydown.space.prevent="selectTag(tag.id)"
              :style="{ backgroundColor: tagColor(tag) }"
              class="inline-flex items-center text-sm font-bold rounded px-3 py-1 text-white shadow-sm transition-colors hover:brightness-110 max-w-full truncate"
            >
              {{ tag.name }}
            </span>
          </template>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.verdict-progress :deep(.p-progressbar-value) {
  background-color: var(--verdict-color) !important;
  justify-content: center;
}
</style>
