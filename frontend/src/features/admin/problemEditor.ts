import { computed, onScopeDispose, ref, watch, type Ref } from 'vue';
import { useRouter } from 'vue-router';
import { ApiError } from '@/api/errors';
import { listProblemTags } from '@/features/problems/api';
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
  const router = useRouter();
  const actor = useAdminActor();
  const draft = ref(newProblem());
  const action = useAdminAction();
  const compile = useAdminAction();
  const upload = useAdminAction();
  const addTag = useAdminAction();
  const availableTags = useAdminQuery(() => listProblemTags());
  const languages = useAdminQuery(listLanguages);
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
    const result = await getAdminProblem(id.value);
    if (!canUpdateProblem(actor.user.value, result.created_by)) {
      throw new ApiError(403, 'PERM_RESOURCE_OWNERSHIP_REQUIRED');
    }
    return result;
  });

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
  const canSave = computed(
    () =>
      !busy.value &&
      !needsCompile.value &&
      !!draft.value.title.trim() &&
      !!draft.value.language_ids.length &&
      [draft.value.time_limit_ms, draft.value.memory_limit_mb, draft.value.stack_limit_mb].every(
        Number.isInteger,
      ) &&
      (!hasChecker.value || (!!draft.value.spj_code?.trim() && !!draft.value.spj_language)) &&
      (!editing || !!detail.data.value),
  );

  function clearCompileFeedback() {
    checkerVersion += 1;
    compiled.value = '';
    diagnostic.value = '';
  }

  watch(checkerSnapshot, clearCompileFeedback, { flush: 'sync' });
  onScopeDispose(clearCompileFeedback);

  async function load() {
    clearCompileFeedback();
    initialChecker.value = '';
    if (!editing) return;
    await detail.load();
    if (detail.data.value?.id !== id.value || !detail.data.value) return;
    draft.value = problemWrite(detail.data.value);
    preservedTags.value = detail.data.value.tags;
    initialChecker.value = checkerSnapshot.value;
  }

  function changeMode(mode: string) {
    if (draft.value.judge_mode === mode) return;
    draft.value.judge_mode = mode;
    draft.value.spj_code = '';
    draft.value.spj_language = '';
  }

  async function save() {
    if (!canSave.value) return;
    const saved = await action.run(() => saveAdminProblem(id.value, draft.value));
    if (saved)
      void router.push({ name: actor.permits('problem:view:all') ? 'AdminProblems' : 'Home' });
  }

  async function verifyChecker() {
    const { judge_mode, spj_code, spj_language } = draft.value;
    if (
      compile.busy.value ||
      !canCompile.value ||
      !hasChecker.value ||
      !spj_code?.trim() ||
      !spj_language
    ) {
      return false;
    }
    clearCompileFeedback();
    const version = checkerVersion;
    const snapshot = checkerSnapshot.value;
    let response: Awaited<ReturnType<typeof compileChecker>> | undefined;
    const verified = await compile.run(async () => {
      response = await compileChecker(judge_mode, { code: spj_code, language: spj_language });
    });
    if (version !== checkerVersion) return false;
    if (!verified) {
      diagnostic.value = compile.error.value;
    } else if (response?.ok === true) {
      compiled.value = snapshot;
    } else {
      diagnostic.value = response?.compile_output || '编译未通过。';
    }
    return isCompiled.value;
  }

  async function uploadImages(files: File[], callback: (urls: string[]) => void) {
    const urls: string[] = [];
    await upload.run(async () => {
      for (const file of files) {
        const image = await uploadProblemImage(file);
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
      const tag = await saveAdminTag(undefined, { name: name.trim(), color, is_enabled: true });
      preservedTags.value = [...preservedTags.value, tag];
      draft.value.tag_ids.push(tag.id);
    });
    if (saved) await availableTags.load();
    return saved;
  }

  if (!editing) {
    watch(
      languages.data,
      (items) => {
        if (items) draft.value.language_ids = items.map((language) => language.id);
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
    canSave,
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
