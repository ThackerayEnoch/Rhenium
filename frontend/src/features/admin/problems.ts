import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, onMounted, ref } from 'vue';
import { ApiError } from '@/api/errors';
import { listProblemTags } from '@/features/problems/api';
import { canUpdateProblem } from './access';
import {
  getAdminProblem,
  listAdminProblems,
  saveAdminProblem,
  type AdminProblem,
  type AdminProblemRow,
  type ProblemWrite,
} from './problemApi';
import { useAdminAction, useAdminActor, useAdminQuery } from './requests';

export function problemWrite(detail: AdminProblem): ProblemWrite {
  const {
    title,
    description,
    display_id,
    examples,
    hint,
    input_desc,
    output_desc,
    code_share,
    judge_case_mode,
    judge_mode,
    memory_limit_mb,
    open_case_result,
    remove_end_blank,
    stack_limit_mb,
    time_limit_ms,
    visibility,
    spj_code,
    spj_language,
    language_ids,
    tags,
  } = detail;
  return {
    title,
    description,
    display_id,
    examples: examples.map((sample) => ({ ...sample })),
    hint,
    input_desc,
    output_desc,
    code_share,
    judge_case_mode,
    judge_mode,
    memory_limit_mb,
    open_case_result,
    remove_end_blank,
    stack_limit_mb,
    time_limit_ms,
    visibility,
    spj_code,
    spj_language,
    language_ids: [...language_ids],
    tag_ids: tags.map((tag) => tag.id),
  };
}

export function useAdminProblemList() {
  const client = useApiClient();
  const notify = useNotify();
  const actor = useAdminActor();
  const canEdit = computed(() => canUpdateProblem(actor.user.value));
  const canCreate = computed(() => actor.permits('problem:create'));
  const canTest = computed(
    () => actor.permits('problem:testcase:manage') || actor.permits('problem:testcase:manage:all'),
  );
  const keyword = ref('');
  const own = ref(false);
  const visibility = ref<number>();
  const tagId = ref<number>();
  const judgeMode = ref<string>();
  const page = ref(1);
  const size = 10;
  const request = useAdminQuery(() =>
    listAdminProblems(
      {
        page: page.value,
        page_size: size,
        keyword: keyword.value.trim() || undefined,
        visibility: visibility.value ?? undefined,
        tag_id: tagId.value ?? undefined,
        judge_mode: judgeMode.value ?? undefined,
        created_by: own.value ? actor.user.value?.id : undefined,
      },
      client,
    ),
  );
  const tags = useAdminQuery(() => listProblemTags(undefined, client));
  const change = useAdminAction();

  async function changeVisibility(row: AdminProblemRow, next: number) {
    if (!canEdit.value || next === row.visibility) return;
    const changed = await change.run(async () => {
      const detail = await getAdminProblem(row.id, client);
      if (!canUpdateProblem(actor.user.value, detail.created_by)) {
        throw new ApiError(403, 'PERM_RESOURCE_OWNERSHIP_REQUIRED');
      }
      await saveAdminProblem(row.id, { ...problemWrite(detail), visibility: next }, client);
    });
    if (changed) notify.success('题目可见性已更新。');
    await request.load();
  }

  function loadPage(index: number) {
    page.value = index;
    void request.load();
  }

  onMounted(() => {
    void request.load();
    void tags.load();
  });

  return {
    request,
    change,
    tags,
    page,
    size,
    keyword,
    own,
    visibility,
    tagId,
    judgeMode,
    loadPage,
    canEdit,
    canCreate,
    canTest,
    changeVisibility,
  };
}
