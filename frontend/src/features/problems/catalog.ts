import { useApiClient } from '@/api/client';
import { apiErrorMessage, isAuthHandled } from '@/api/errors';
import { useNotify } from '@/shared/notify';
import { computed, onScopeDispose, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { listProblemTags, listProblems, type ProblemListItem, type ProblemTag } from './api';
import {
  lastProblemPage,
  problemQueryFromRoute,
  problemRouteQuery,
  PROBLEM_PAGE_SIZE,
  randomProblemPage,
} from './state';

export function useProblemCatalog() {
  const client = useApiClient();
  const route = useRoute();
  const router = useRouter();
  const rows = ref<ProblemListItem[]>([]);
  const tags = ref<ProblemTag[]>([]);
  const total = ref(0);
  const loading = ref(true);
  const tagsLoading = ref(true);
  const failed = ref(false);
  const notify = useNotify();
  const tagsFailed = ref(false);
  const randomLoading = ref(false);
  const draftKeyword = ref('');
  let requestVersion = 0;

  const query = computed(() => problemQueryFromRoute(route.query));
  const page = computed(() => query.value.page);
  const totalPages = computed(() => lastProblemPage(total.value));
  async function loadProblems() {
    const version = ++requestVersion;
    loading.value = true;
    failed.value = false;
    try {
      const result = await listProblems(query.value, client);
      if (version !== requestVersion) return;
      rows.value = result.items;
      total.value = result.total;
      const lastPage = lastProblemPage(result.total, result.page_size);
      if (result.total > 0 && page.value > lastPage) {
        await router.replace({ query: problemRouteQuery({ ...query.value, page: lastPage }) });
      }
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      if (version === requestVersion) {
        failed.value = true;
        notify.error(apiErrorMessage(reason, '题目列表暂时无法加载。'));
      }
    } finally {
      if (version === requestVersion) loading.value = false;
    }
  }

  async function loadTags() {
    tagsLoading.value = true;
    tagsFailed.value = false;
    try {
      tags.value = await listProblemTags(undefined, client);
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      tagsFailed.value = true;
      notify.error(apiErrorMessage(reason, '标签加载失败。'));
    } finally {
      tagsLoading.value = false;
    }
  }

  function search() {
    const keyword = draftKeyword.value.trim();
    void router.push({
      query: problemRouteQuery({ page: 1, keyword, tag_id: query.value.tag_id }),
    });
  }

  function selectTag(tagId?: number) {
    const { keyword, tag_id: activeTagId } = query.value;
    void router.push({
      query: problemRouteQuery({
        page: 1,
        keyword,
        tag_id: tagId === activeTagId ? undefined : tagId,
      }),
    });
  }

  function goToPage(nextPage: number) {
    if (nextPage < 1 || nextPage > totalPages.value || nextPage === page.value) return;
    void router.push({ query: problemRouteQuery({ ...query.value, page: nextPage }) });
  }

  async function randomProblem() {
    if (randomLoading.value) return;
    randomLoading.value = true;
    const version = requestVersion;
    const activeQuery = query.value;
    try {
      const first = await listProblems({ ...activeQuery, page: 1, page_size: 1 }, client);
      if (version !== requestVersion) return;
      const randomPage = randomProblemPage(first.total, PROBLEM_PAGE_SIZE);
      if (!randomPage) return;
      const result = await listProblems(
        {
          ...activeQuery,
          page: randomPage,
          page_size: PROBLEM_PAGE_SIZE,
        },
        client,
      );
      const item = result.items[Math.floor(Math.random() * result.items.length)];
      if (version === requestVersion && item) await router.push(`/problems/${item.id}`);
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      if (version === requestVersion) {
        failed.value = true;
        notify.error(apiErrorMessage(reason, '题目列表暂时无法加载。'));
      }
    } finally {
      randomLoading.value = false;
    }
  }

  onScopeDispose(() => {
    requestVersion += 1;
  });

  watch(
    () => route.query,
    () => {
      draftKeyword.value = query.value.keyword ?? '';
      void loadProblems();
    },
    { immediate: true, deep: true },
  );
  void loadTags();

  return {
    rows,
    tags,
    total,
    loading,
    tagsLoading,
    failed,
    tagsFailed,
    randomLoading,
    draftKeyword,
    query,
    page,
    loadProblems,
    search,
    selectTag,
    goToPage,
    randomProblem,
  };
}

export function tagColor(tag: ProblemTag) {
  return tag.color && /^#[0-9a-f]{6}$/i.test(tag.color) ? tag.color : '#64748b';
}

export function acceptancePercentage(item: ProblemListItem): number {
  if (item.submission_count <= 0) return 0;
  return Number(((item.ac_count / item.submission_count) * 100).toFixed(2));
}
