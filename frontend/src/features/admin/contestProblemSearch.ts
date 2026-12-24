import { useApiClient } from '@/api/client';
import { computed, ref, watch } from 'vue';
import { listProblems, listProblemTags, type ProblemPage } from '@/features/problems/api';
import { listAdminProblems } from './problemApi';
import { useAdminActor, useAdminQuery } from './requests';

export function useAdminContestProblemSearch() {
  const client = useApiClient();
  const actor = useAdminActor();
  const keyword = ref('');
  const tagId = ref<number>();
  const own = ref(false);
  const page = ref(1);
  const pageSize = 20;
  const canSearchOwn = computed(() => actor.permits('problem:view:all'));
  const submittedKeyword = ref('');
  const rows = useAdminQuery<ProblemPage>(async () => {
    const query = {
      page: page.value,
      page_size: pageSize,
      keyword: submittedKeyword.value || undefined,
      tag_id: tagId.value ?? undefined,
    };
    return canSearchOwn.value
      ? listAdminProblems(
          { ...query, created_by: own.value ? actor.user.value?.id : undefined },
          client,
        )
      : listProblems(query, client);
  });
  const tags = useAdminQuery(() => listProblemTags(undefined, client));

  watch([tagId, own], () => {
    page.value = 1;
    void rows.load();
  });
  return {
    keyword,
    tagId,
    own,
    canSearchOwn,
    page,
    pageSize,
    rows,
    tags,
    setPage: async (nextPage: number) => {
      page.value = nextPage;
      await rows.load();
    },
    search: () => {
      submittedKeyword.value = keyword.value.trim();
      page.value = 1;
      return rows.load();
    },
    reload: () => {
      void rows.load();
      void tags.load();
    },
  };
}
