import { useApiClient } from '@/api/client';
import { computed, onScopeDispose, ref, watch, type Ref } from 'vue';
import { useRouter } from 'vue-router';
import { useNotify } from '@/shared/notify';
import { ApiError } from '@/api/errors';
import { listProblemTags } from '@/features/problems/api';
import { defaultAllowedLanguageIds } from '@/features/problems/languages';
import { listLanguages } from '@/features/submissions/api';
import { canUpdateProblem } from './access';
import {
  compileChecker,
  getAdminProblem,
  saveAdminProblem,
  saveAdminTag,
  uploadProblemImage,
  type ProblemWrite,
} from './problemApi';
import { problemWrite } from './problems';
import { useAdminAction, useAdminActor, useAdminQuery } from './requests';

export type ProblemSaveIssue = {
  field: string;
  advanced?: boolean;
  exampleIndex?: number;
  message: string;
};

const codepointLen = (value: string) => Array.from(value).length;
const encoder = new TextEncoder();
const utf8Bytes = (value: string) => encoder.encode(value).length;
const hasNul = (value?: string | null) => value?.includes('\0') ?? false;

function integerInRange(value: number, min: number, max: number) {
  return Number.isInteger(value) && value >= min && value <= max;
}

function checkerFieldsIssue(problem: ProblemWrite): ProblemSaveIssue | null {
  const issue = (message: string) => ({ field: 'checker', advanced: true, message });
  const code = problem.spj_code ?? '';
  const language = problem.spj_language ?? '';
  if (hasNul(code) || utf8Bytes(code) > 65536) {
    return issue('判题代码不能包含 NUL 字符，且不能超过 64 KiB。');
  }
  if (hasNul(language) || codepointLen(language) > 16) {
    return issue('判题语言不能包含 NUL 字符，且不能超过 16 个字符。');
  }
  if (problem.judge_mode !== 'default' && (!code.trim() || !language.trim())) {
    return issue('请填写判题代码并选择编译语言。');
  }
  return null;
}

export function validateProblemDraft(
  problem: ProblemWrite,
  enabledLanguageIds?: Set<number>,
): ProblemSaveIssue | null {
  const title = problem.title.trim();
  if (!title || codepointLen(title) > 128 || hasNul(title)) {
    return {
      field: 'title',
      message: '题目标题不能为空，不能包含 NUL 字符，且不超过 128 个字符。',
    };
  }
  const displayId = problem.display_id?.trim();
  if (displayId && !/^[A-Za-z0-9_-]{1,32}$/.test(displayId)) {
    return {
      field: 'display-id',
      message: '展示 ID 仅支持 1 至 32 个字母、数字、下划线或连字符。',
    };
  }
  if (problem.visibility !== 1 && problem.visibility !== 2) {
    return { field: 'visibility', message: '题目可见性必须为公开或隐藏。' };
  }
  if (!['default', 'spj', 'interactive'].includes(problem.judge_mode)) {
    return { field: 'judge-mode', advanced: true, message: '请选择有效的判题模式。' };
  }
  if (!integerInRange(problem.time_limit_ms, 100, 30000)) {
    return { field: 'time_limit_ms', message: '时间限制必须是 100 至 30000 ms 的整数。' };
  }
  if (!integerInRange(problem.memory_limit_mb, 16, 2048)) {
    return { field: 'memory_limit_mb', message: '内存限制必须是 16 至 2048 MiB 的整数。' };
  }
  if (!integerInRange(problem.stack_limit_mb, 16, 2048)) {
    return {
      field: 'stack_limit_mb',
      advanced: true,
      message: '栈限制必须是 16 至 2048 MiB 的整数。',
    };
  }
  if (problem.examples.length > 20) return { field: 'examples', message: '样例不能超过 20 组。' };
  for (const [index, sample] of problem.examples.entries()) {
    for (const side of ['input', 'output'] as const) {
      if (hasNul(sample[side]) || utf8Bytes(sample[side]) > 65536) {
        return {
          field: `sample-${side}-${index}`,
          exampleIndex: index,
          message: `样例 ${index + 1} 的${side === 'input' ? '输入' : '输出'}不能包含 NUL 字符，且不能超过 64 KiB。`,
        };
      }
    }
  }
  if (!integerInRange(problem.language_ids.length, 1, 50)) {
    return { field: 'language_ids', message: '请选择 1 至 50 种允许提交的语言。' };
  }
  if (enabledLanguageIds && problem.language_ids.some((id) => !enabledLanguageIds.has(id))) {
    return { field: 'language_ids', message: '所选提交语言包含未启用的语言。' };
  }
  if (problem.tag_ids.length > 20) return { field: 'tags', message: '标签不能超过 20 个。' };
  for (const field of ['description', 'input_desc', 'output_desc', 'hint'] as const) {
    if (hasNul(problem[field])) return { field, message: '题面内容不能包含 NUL 字符。' };
  }
  return checkerFieldsIssue(problem);
}

function newProblem(): ProblemWrite {
  return {
    title: '',
    display_id: '',
    description: '',
    input_desc: '',
    output_desc: '',
    hint: '',
    time_limit_ms: 1000,
    memory_limit_mb: 512,
    stack_limit_mb: 512,
    visibility: 2,
    judge_mode: 'default',
    judge_case_mode: 'fail_fast',
    code_share: false,
    remove_end_blank: true,
    open_case_result: true,
    spj_code: '',
    spj_language: '',
    tag_ids: [],
    language_ids: [],
    examples: [{ input: '', output: '' }],
  };
}

export function useProblemEditor(id: Ref<number | undefined>, editing: boolean) {
  const client = useApiClient();
  const router = useRouter();
  const notify = useNotify();
  const actor = useAdminActor();
  const draft = ref(newProblem());
  const action = useAdminAction();
  const compile = useAdminAction({ notifyError: false });
  const upload = useAdminAction();
  const addTag = useAdminAction();
  const availableTags = useAdminQuery(() => listProblemTags(undefined, client));
  const languages = useAdminQuery(() => listLanguages(client));
  const preservedTags = ref<NonNullable<typeof availableTags.data.value>>([]);
  const diagnostic = ref('');
  const compiled = ref('');
  const initialChecker = ref('');
  let checkerVersion = 0;
  const canCompile = computed(() => actor.permits('problem:update'));
  const canCreateTag = computed(() => actor.permits('tag:manage'));
  const checkerSnapshot = computed(() =>
    JSON.stringify([draft.value.judge_mode, draft.value.spj_language, draft.value.spj_code]),
  );
  const hasChecker = computed(() => draft.value.judge_mode !== 'default');
  const detail = useAdminQuery(async () => {
    if (!id.value) throw new ApiError(404, 'PROBLEM_NOT_FOUND');
    const result = await getAdminProblem(id.value, client);
    if (!canUpdateProblem(actor.user.value, result.created_by)) {
      throw new ApiError(403, 'PERM_RESOURCE_OWNERSHIP_REQUIRED');
    }
    return result;
  });

  const enabledLanguageIds = computed(
    () => languages.data.value && new Set(languages.data.value.map(({ id }) => id)),
  );
  const spjLanguages = computed(() => languages.data.value?.filter((item) => item.is_spj) ?? []);
  const tags = computed(() =>
    draft.value.tag_ids.flatMap((tagId) => {
      const tag =
        availableTags.data.value?.find((item) => item.id === tagId) ??
        preservedTags.value.find((item) => item.id === tagId);
      return tag ? [tag] : [];
    }),
  );
  const isCompiled = computed(() => compiled.value === checkerSnapshot.value);
  const needsCompile = computed(
    () =>
      hasChecker.value &&
      canCompile.value &&
      !isCompiled.value &&
      initialChecker.value !== checkerSnapshot.value,
  );
  const busy = computed(
    () => action.busy.value || compile.busy.value || upload.busy.value || addTag.busy.value,
  );
  const canAttemptSave = computed(
    () =>
      !busy.value &&
      (!editing ||
        (!detail.loading.value && detail.data.value?.id === id.value && !!detail.data.value)),
  );
  const saveIssue = computed<ProblemSaveIssue | null>(
    () =>
      validateProblemDraft(draft.value, enabledLanguageIds.value) ??
      (needsCompile.value
        ? { field: 'checker', advanced: true, message: '请先编译当前判题代码。' }
        : null),
  );

  function ensureDefaultSpjLanguage() {
    const [first] = spjLanguages.value;
    if (!hasChecker.value || !first) return;
    const current = draft.value.spj_language;
    if (spjLanguages.value.some(({ name }) => name === current)) return;
    draft.value.spj_language =
      spjLanguages.value.find(({ name }) => name === 'C++ 11')?.name ?? first.name;
  }

  function filterDisabledLanguages() {
    const enabled = enabledLanguageIds.value;
    if (!editing || !enabled || detail.data.value?.id !== id.value) return;
    draft.value.language_ids = draft.value.language_ids.filter((id) => enabled.has(id));
  }

  function clearCompileFeedback() {
    checkerVersion += 1;
    compiled.value = '';
    diagnostic.value = '';
  }

  watch(checkerSnapshot, clearCompileFeedback, { flush: 'sync' });
  onScopeDispose(clearCompileFeedback);
  watch(
    [() => draft.value.judge_mode, () => draft.value.spj_language, spjLanguages],
    ensureDefaultSpjLanguage,
  );
  watch(enabledLanguageIds, filterDisabledLanguages);

  async function load() {
    clearCompileFeedback();
    initialChecker.value = '';
    if (!editing) return;
    await detail.load();
    if (detail.data.value?.id !== id.value || !detail.data.value) return;
    draft.value = problemWrite(detail.data.value);
    preservedTags.value = detail.data.value.tags;
    initialChecker.value = checkerSnapshot.value;
    ensureDefaultSpjLanguage();
    filterDisabledLanguages();
  }

  function changeMode(mode: string) {
    if (draft.value.judge_mode === mode) return;
    draft.value.judge_mode = mode;
    draft.value.spj_code = '';
    if (mode === 'default') draft.value.spj_language = '';
    ensureDefaultSpjLanguage();
  }

  async function save() {
    if (!canAttemptSave.value || saveIssue.value) return;
    const saved = await action.run(() => saveAdminProblem(id.value, draft.value, client));
    if (saved) {
      notify.success(editing ? '题目已保存。' : '题目已创建。');
      void router.push({ name: actor.permits('problem:view:all') ? 'AdminProblems' : 'Home' });
    }
  }

  async function verifyChecker() {
    const { judge_mode, spj_code, spj_language } = draft.value;
    if (compile.busy.value || !canCompile.value || !hasChecker.value) return false;
    const issue = checkerFieldsIssue(draft.value);
    if (issue || !spj_code || !spj_language) {
      notify.error(issue?.message ?? '请填写判题代码并选择编译语言。');
      return false;
    }
    clearCompileFeedback();
    const version = checkerVersion;
    const snapshot = checkerSnapshot.value;
    let response: Awaited<ReturnType<typeof compileChecker>> | undefined;
    const verified = await compile.run(async () => {
      response = await compileChecker(
        judge_mode,
        { code: spj_code, language: spj_language },
        client,
      );
    });
    if (version !== checkerVersion) return false;
    if (!verified) {
      notify.error(compile.error.value);
    } else if (response?.ok === true) {
      compiled.value = snapshot;
      notify.success('编译成功。');
    } else {
      diagnostic.value = response?.compile_output ?? '';
      notify.error('编译未通过。');
    }
    return isCompiled.value;
  }

  async function uploadImages(files: File[], callback: (urls: string[]) => void) {
    const urls: string[] = [];
    await upload.run(async () => {
      for (const file of files) {
        const image = await uploadProblemImage(file, client);
        if (!/^\/api\/uploads\/problem\/[A-Za-z0-9_-]+\.(?:jpe?g|png|gif|webp)$/i.test(image.url)) {
          throw new Error('Unexpected problem image URL');
        }
        urls.push(image.url);
      }
    });
    callback(urls);
  }

  async function createTag(name: string, color: string) {
    if (!canCreateTag.value || !name.trim()) return false;
    const saved = await addTag.run(async () => {
      const tag = await saveAdminTag(
        undefined,
        { name: name.trim(), color, is_enabled: true },
        client,
      );
      preservedTags.value = [...preservedTags.value, tag];
      draft.value.tag_ids.push(tag.id);
    });
    if (saved) {
      notify.success('标签已创建。');
      await availableTags.load();
    }
    return saved;
  }

  if (!editing) {
    watch(
      languages.data,
      (items) => {
        if (items) draft.value.language_ids = defaultAllowedLanguageIds(items);
      },
      { once: true },
    );
  }
  watch(id, () => void load(), { immediate: true });
  void availableTags.load();
  void languages.load();

  return {
    draft,
    action,
    compile,
    upload,
    addTag,
    availableTags,
    languages,
    diagnostic,
    tags,
    detail,
    canCompile,
    canCreateTag,
    hasChecker,
    canAttemptSave,
    saveIssue,
    isCompiled,
    spjLanguages,
    busy,
    load,
    changeMode,
    save,
    verifyChecker,
    uploadImages,
    createTag,
  };
}
