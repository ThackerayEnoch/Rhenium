import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, ref, watch } from 'vue';
import { ApiError } from '@/api/errors';
import {
  getAdminContest,
  listAdminContests,
  updateAdminContest,
  type AdminContest,
  type AdminContestQuery,
  type ContestWrite,
} from './contestApi';
import { useAdminAction, useAdminActor, useAdminQuery } from './requests';

export function useAdminContestList() {
  const client = useApiClient();
  const actor = useAdminActor();
  const scope = ref<AdminContestQuery['scope']>('mine');
  const keyword = ref('');
  const submittedKeyword = ref('');
  const page = ref(1);
  const pageSize = 20;
  const filters = computed<AdminContestQuery>(() => ({
    page: page.value,
    page_size: pageSize,
    keyword: submittedKeyword.value || undefined,
    scope: scope.value,
  }));
  const rows = useAdminQuery(async () => listAdminContests(filters.value, client));
  const action = useAdminAction();
  const notify = useNotify();
  const canCreate = computed(() => actor.permits('contest:create'));
  const canViewAll = computed(() => actor.permits('contest:view:all'));
  const canWrite = computed(
    () => actor.permits('contest:update') || actor.permits('contest:update:all'),
  );

  watch(scope, () => {
    page.value = 1;
    void rows.load();
  });
  void rows.load();

  function search() {
    submittedKeyword.value = keyword.value.trim();
    if (scope.value === 'all') return setPage(1);
    scope.value = 'all';
  }

  async function setPage(nextPage: number) {
    page.value = nextPage;
    await rows.load();
  }

  async function toggleVisibility(row: AdminContest, visible: boolean) {
    if (action.busy.value || !row.can_edit_core) return;
    const completed = await action.run(async () => {
      const current = await getAdminContest(row.id, client);
      if (!current.can_edit_core) throw new ApiError(403, 'PERM_RESOURCE_OWNERSHIP_REQUIRED');
      const body: ContestWrite = {
        access_mode: current.access_mode,
        code_share: current.code_share,
        description: current.description,
        end_time: current.end_time,
        hide_admin_in_rank: current.hide_admin_in_rank,
        is_visible: visible,
        language_ids: current.language_ids,
        open_case_result: current.open_case_result,
        problems: current.problems,
        start_time: current.start_time,
        title: current.title,
      };
      await updateAdminContest(row.id, body, client);
    });
    if (completed) notify.success('比赛可见性已更新。');
    await rows.load();
    return completed;
  }

  return {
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
  };
}
