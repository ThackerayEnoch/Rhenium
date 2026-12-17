<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { RouterLink, useRoute, useRouter } from 'vue-router';
import Button from 'primevue/button';
import InputText from 'primevue/inputtext';
import ProgressBar from 'primevue/progressbar';
import Tag from 'primevue/tag';
import {
  listProblemTags,
  listProblems,
  type ProblemListItem,
  type ProblemTag,
} from '@/features/problems/api';
import {
  lastProblemPage,
  problemQueryFromRoute,
  problemRouteQuery,
  PROBLEM_PAGE_SIZE,
  randomProblemPage,
} from '@/features/problems/state';
import EmptyState from '@/shared/EmptyState.vue';
import LoadingState from '@/shared/LoadingState.vue';

const route = useRoute();
const router = useRouter();
const rows = ref<ProblemListItem[]>([]);
const tags = ref<ProblemTag[]>([]);
const selected = ref<ProblemListItem | null>(null);
const total = ref(0);
const loading = ref(true);
const tagsLoading = ref(true);
const failed = ref(false);
const tagsFailed = ref(false);
const randomLoading = ref(false);
const draftKeyword = ref('');
let requestVersion = 0;

const query = computed(() => problemQueryFromRoute(route.query));
const page = computed(() => query.value.page);
const totalPages = computed(() => lastProblemPage(total.value));
const selectedAccuracy = computed(() => {
  if (!selected.value || selected.value.submission_count <= 0) return 0;
  return Math.round((selected.value.ac_count / selected.value.submission_count) * 10000) / 100;
});

function tagColor(tag: ProblemTag) {
  return tag.color && /^#[0-9a-f]{6}$/i.test(tag.color) ? tag.color : '#64748b';
}

function accuracy(item: ProblemListItem) {
  if (item.submission_count <= 0) return '—';
  return `${((item.ac_count / item.submission_count) * 100).toFixed(2)}%`;
}

async function loadProblems() {
  const version = ++requestVersion;
  loading.value = true;
  failed.value = false;
  try {
    const result = await listProblems(query.value);
    if (version !== requestVersion) return;
    rows.value = result.items;
    total.value = result.total;
    selected.value =
      selected.value && result.items.some((item) => item.id === selected.value?.id)
        ? selected.value
        : (result.items[0] ?? null);
    const lastPage = lastProblemPage(result.total, result.page_size);
    if (result.total > 0 && page.value > lastPage) {
      await router.replace({ query: problemRouteQuery({ ...query.value, page: lastPage }) });
    }
  } catch {
    if (version === requestVersion) failed.value = true;
  } finally {
    if (version === requestVersion) loading.value = false;
  }
}

async function loadTags() {
  tagsLoading.value = true;
  tagsFailed.value = false;
  try {
    tags.value = await listProblemTags();
  } catch {
    tagsFailed.value = true;
  } finally {
    tagsLoading.value = false;
  }
}

function search() {
  const keyword = draftKeyword.value.trim();
  void router.push({ query: problemRouteQuery({ page: 1, keyword, tag_id: query.value.tag_id }) });
}

function selectTag(tagId?: number) {
  void router.push({
    query: problemRouteQuery({ page: 1, keyword: query.value.keyword, tag_id: tagId }),
  });
}

function goToPage(nextPage: number) {
  if (nextPage < 1 || nextPage > totalPages.value || nextPage === page.value) return;
  void router.push({ query: problemRouteQuery({ ...query.value, page: nextPage }) });
}

async function randomProblem() {
  if (randomLoading.value) return;
  randomLoading.value = true;
  try {
    const first = await listProblems({ ...query.value, page: 1, page_size: 1 });
    const randomPage = randomProblemPage(first.total, PROBLEM_PAGE_SIZE);
    if (!randomPage) return;
    const result = await listProblems({
      ...query.value,
      page: randomPage,
      page_size: PROBLEM_PAGE_SIZE,
    });
    const item = result.items[Math.floor(Math.random() * result.items.length)];
    if (item) await router.push(`/problems/${item.id}`);
  } catch {
    failed.value = true;
  } finally {
    randomLoading.value = false;
  }
}

watch(
  () => route.query,
  () => {
    draftKeyword.value = query.value.keyword ?? '';
    void loadProblems();
  },
  { immediate: true, deep: true },
);
void loadTags();
</script>

<template>
  <section class="w-full h-full flex max-[767px]:flex-col" aria-labelledby="problems-title">
    <div class="w-[75%] h-full flex flex-col max-[767px]:w-full">
      <section class="w-full p-4 mb-4 shadow-lg bg-white dark:bg-gray-800" aria-label="题目筛选">
        <div class="flex justify-between items-center mb-4 gap-2 flex-wrap">
          <h1 id="problems-title" class="text-2xl font-bold m-0">题目列表</h1>
          <div class="flex flex-1 min-w-[12rem] max-w-[75%] max-[767px]:max-w-full">
            <InputText
              v-model="draftKeyword"
              placeholder="题目名"
              class="rounded-none flex-1"
              @keyup.enter="search"
            />
            <Button
              icon="pi pi-search"
              aria-label="搜索题目"
              severity="secondary"
              text
              class="rounded-none"
              @click="search"
            />
          </div>
          <Button
            icon="pi pi-sync"
            aria-label="刷新题目"
            rounded
            severity="secondary"
            :loading="loading"
            @click="loadProblems"
          />
          <Button
            icon="pi pi-shuffle"
            label="随机一题"
            :loading="randomLoading"
            @click="randomProblem"
          />
        </div>
        <div class="flex items-center mb-0 flex-wrap gap-2">
          <span class="mr-2 text-lg font-bold">题库</span>
          <Button
            label="全部"
            outlined
            class="p-button-outlined custom-button p-button-md"
            :severity="!query.tag_id ? 'primary' : 'secondary'"
            @click="selectTag()"
          />
          <span v-if="tagsLoading" class="text-sm text-gray-500">正在加载标签…</span>
          <span v-else-if="tagsFailed" class="text-sm text-gray-500">标签加载失败</span>
          <Button
            v-for="tag in tags"
            :key="tag.id"
            :label="tag.name"
            outlined
            class="p-button-outlined custom-button"
            :style="{ borderColor: tagColor(tag), color: tagColor(tag) }"
            :aria-pressed="query.tag_id === tag.id"
            @click="selectTag(tag.id)"
          />
        </div>
      </section>

      <section class="w-full h-[75%] p-4 shadow-lg bg-white dark:bg-gray-800" aria-live="polite">
        <LoadingState v-if="loading" />
        <div
          v-else-if="failed"
          class="flex flex-col items-center justify-center gap-3"
          role="alert"
        >
          <p>题目列表暂时无法加载。</p>
          <Button label="重试" severity="secondary" @click="loadProblems" />
        </div>
        <EmptyState
          v-else-if="rows.length === 0"
          title="暂无题目"
          description="当前筛选条件下没有可显示的题目。"
        />
        <template v-else>
          <div class="overflow-x-auto">
            <table class="w-full min-w-[60%] border-collapse text-left">
              <thead>
                <tr>
                  <th
                    class="border-b border-surface px-3 py-3 font-semibold text-surface-700"
                    scope="col"
                  >
                    状态
                  </th>
                  <th
                    class="border-b border-surface px-3 py-3 font-semibold text-surface-700"
                    scope="col"
                  >
                    题目ID
                  </th>
                  <th
                    class="border-b border-surface px-3 py-3 font-semibold text-surface-700"
                    scope="col"
                  >
                    题目名称
                  </th>
                  <th
                    class="border-b border-surface px-3 py-3 font-semibold text-surface-700"
                    scope="col"
                  >
                    题目标签
                  </th>
                  <th
                    class="border-b border-surface px-3 py-3 font-semibold text-surface-700"
                    scope="col"
                  >
                    总提交
                  </th>
                  <th
                    class="border-b border-surface px-3 py-3 font-semibold text-surface-700"
                    scope="col"
                  >
                    通过次数
                  </th>
                  <th
                    class="border-b border-surface px-3 py-3 font-semibold text-surface-700"
                    scope="col"
                  >
                    通过率
                  </th>
                </tr>
              </thead>
              <tbody>
                <tr
                  v-for="item in rows"
                  :key="item.id"
                  :class="{ 'is-selected': selected?.id === item.id }"
                  @mouseenter="selected = item"
                >
                  <td aria-label="个人状态未提供">—</td>
                  <td class="border-b border-surface px-3 py-3 text-surface-700">
                    {{ item.display_id ?? item.id }}
                  </td>
                  <td class="border-b border-surface px-3 py-3 text-surface-700">
                    <RouterLink :to="`/problems/${item.id}`">{{ item.title }}</RouterLink>
                  </td>
                  <td class="border-b border-surface px-3 py-3 text-surface-700">
                    <div class="flex overflow-x-hidden gap-1 max-w-[250px]">
                      <span
                        v-for="tag in item.tags"
                        :key="tag.id"
                        class="whitespace-nowrap rounded px-2 py-1 text-sm font-bold text-white shadow-sm"
                        :style="{ backgroundColor: tagColor(tag) }"
                        >{{ tag.name }}</span
                      >
                    </div>
                  </td>
                  <td class="border-b border-surface px-3 py-3 text-surface-700">
                    {{ item.submission_count }}
                  </td>
                  <td class="border-b border-surface px-3 py-3 text-surface-700">
                    {{ item.ac_count }}
                  </td>
                  <td class="border-b border-surface px-3 py-3 text-surface-700">
                    {{ accuracy(item) }}
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
          <nav class="flex flex-wrap items-center justify-center gap-4 pt-4" aria-label="题目分页">
            <Button
              label="上一页"
              severity="secondary"
              :disabled="page <= 1 || loading"
              @click="goToPage(page - 1)"
            />
            <span>第 {{ page }} / {{ totalPages }} 页 · 共 {{ total }} 题</span>
            <Button
              label="下一页"
              severity="secondary"
              :disabled="page >= totalPages || loading"
              @click="goToPage(page + 1)"
            />
          </nav>
        </template>
      </section>
    </div>

    <div
      class="fixed right-10 top-22 flex max-h-[calc(100vh-5.5rem)] w-[22%] flex-col gap-4 overflow-y-auto max-[767px]:static max-[767px]:max-h-none max-[767px]:w-full"
      aria-label="题目统计和标签"
    >
      <section class="bg-white p-4 shadow-md dark:bg-gray-800">
        <h2 class="text-xl font-bold text-center mb-4">
          {{ selected?.title ?? '请点击或悬停鼠标至问题行查看提交状态' }}
        </h2>
        <div class="flex flex-col gap-4">
          <div class="flex items-center justify-between">
            <span class="mr-2 w-16 font-bold">AC</span
            ><ProgressBar :value="selectedAccuracy" class="w-full" :showValue="false" />
          </div>
          <div class="flex items-center justify-between">
            <span class="mr-2 w-16 font-bold">总提交</span
            ><strong>{{ selected?.submission_count ?? 0 }}</strong>
          </div>
          <div class="flex items-center justify-between">
            <span class="mr-2 w-16 font-bold">通过次数</span
            ><strong>{{ selected?.ac_count ?? 0 }}</strong>
          </div>
          <div class="flex items-center justify-between">
            <span class="mr-2 w-16 font-bold">通过率</span
            ><strong>{{ selected ? `${selectedAccuracy}%` : '0%' }}</strong>
          </div>
        </div>
      </section>
      <section class="bg-white p-4 shadow-md dark:bg-gray-800">
        <h2 class="text-lg font-semibold mb-3 text-gray-700 dark:text-gray-200">当前题目标签</h2>
        <div class="flex flex-wrap gap-2">
          <span
            v-for="tag in selected?.tags ?? []"
            :key="tag.id"
            class="inline-flex items-center rounded px-3 py-1 text-sm font-bold text-white shadow-sm"
            :style="{ backgroundColor: tagColor(tag) }"
            >{{ tag.name }}</span
          >
          <span v-if="!selected?.tags.length">—</span>
        </div>
      </section>
      <section class="mb-4 bg-white p-4 shadow-md dark:bg-gray-800">
        <h2 class="text-lg font-semibold mb-3 text-gray-700 dark:text-gray-200">全部标签</h2>
        <div class="flex flex-wrap gap-2">
          <button
            v-for="tag in tags"
            :key="tag.id"
            type="button"
            class="inline-flex items-center rounded px-3 py-1 text-sm font-bold text-white shadow-sm hover:brightness-110"
            :style="{ backgroundColor: tagColor(tag) }"
            @click="selectTag(tag.id)"
          >
            {{ tag.name }}
          </button>
          <span v-if="tags.length === 0">—</span>
        </div>
      </section>
    </div>
  </section>
</template>
