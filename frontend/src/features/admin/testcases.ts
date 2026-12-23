import { useNotify } from '@/shared/notify';
import { computed, ref, shallowRef, watch, type Ref } from 'vue';
import { ApiError } from '@/api/errors';
import {
  createTestcase,
  deleteTestcase,
  downloadTestcase,
  exportTestcases,
  getTestcase,
  listTestcases,
  replaceTestcaseFiles,
  updateTestcase,
  uploadTestcaseZip,
  type Testcase,
  type TestcaseUpdate,
} from './problemApi';
import { useAdminAction, useAdminError, useAdminQuery } from './requests';

const inlineLimit = 1024 * 1024;

function testcasePairs(files: File[]) {
  const pairs = new Map<string, { in?: File; out?: File }>();
  for (const file of files) {
    const match = /^([A-Za-z0-9_-]+)\.(in|out)$/.exec(file.name);
    if (!match?.[1] || (match[2] !== 'in' && match[2] !== 'out') || file.size > inlineLimit) {
      throw new Error('请选择成对且不超过 1 MiB 的 .in 与 .out 文件。较大的文件请使用 ZIP。');
    }
    const stem = match[1];
    const side = match[2];
    const pair = pairs.get(stem) ?? {};
    if (pair[side]) throw new Error(`测试点 ${stem} 存在重复文件。`);
    pair[side] = file;
    pairs.set(stem, pair);
  }
  return Array.from(pairs, ([stem, pair]) => {
    if (!pair.in || !pair.out) throw new Error(`测试点 ${stem} 缺少配对文件。`);
    return { input: pair.in, output: pair.out };
  });
}

function definiteFailure(reason: unknown) {
  return (
    reason instanceof ApiError &&
    reason.status >= 400 &&
    reason.status < 500 &&
    reason.status !== 401 &&
    reason.status !== 408
  );
}

function downloadBlob(data: Blob, filename: string) {
  const url = URL.createObjectURL(data);
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  link.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function useTestcases(id: Ref<number | undefined>) {
  const notify = useNotify();
  const selected = ref<Testcase[]>([]);
  const request = useAdminQuery(async () => {
    if (!id.value) throw new ApiError(404, 'PROBLEM_NOT_FOUND');
    return listTestcases(id.value);
  });
  const target = shallowRef<Testcase>();
  const preview = useAdminQuery(async () => {
    if (!id.value || !target.value) throw new ApiError(404, 'PROBLEM_TESTCASE_MISSING');
    return getTestcase(id.value, target.value.id);
  });
  const action = useAdminAction();
  const download = useAdminAction();
  const batchResult = ref('');
  const uploadMessage = ref('');
  const uploadProgress = ref(0);
  const completedFiles = shallowRef<File[]>([]);
  const uploadNeedsRefresh = ref(false);
  const handleError = useAdminError();
  const rows = computed(() => request.data.value ?? []);

  async function refresh() {
    const retained = new Set(selected.value.map((item) => item.id));
    await request.load();
    if (!request.error.value) selected.value = rows.value.filter((row) => retained.has(row.id));
  }

  async function edit(row: Testcase) {
    target.value = row;
    preview.clear();
    await preview.load();
  }

  async function saveUpdate(update: TestcaseUpdate) {
    const problemId = id.value;
    const row = target.value;
    if (!row || !problemId) return false;
    const data = preview.data.value;
    if (!data || data.id !== row.id) return false;
    const body: TestcaseUpdate = {
      sort_order: update.sort_order !== row.sort_order ? update.sort_order : undefined,
      is_enabled: update.is_enabled !== row.is_enabled ? update.is_enabled : undefined,
      input_content:
        !data.input_truncated && update.input_content !== data.input_content
          ? update.input_content
          : undefined,
      output_content:
        !data.output_truncated && update.output_content !== data.output_content
          ? update.output_content
          : undefined,
    };
    if (Object.values(body).every((value) => value === undefined)) return true;
    const saved = await action.run(() => updateTestcase(problemId, row.id, body));
    if (id.value !== problemId) return false;
    if (saved) {
      notify.success('测试点已保存。');
      await refresh();
    }
    return saved;
  }

  async function saveNew(input: string, output: string, sort: number, enabled: boolean) {
    const problemId = id.value;
    if (!problemId) return false;
    const saved = await action.run(() =>
      createTestcase(problemId, {
        input_content: input,
        output_content: output,
        sort_order: sort,
        is_enabled: enabled,
      }),
    );
    if (id.value !== problemId) return false;
    if (saved) {
      notify.success('测试点已保存。');
      await refresh();
    }
    return saved;
  }

  async function replace(row: Testcase, input: File | null, output: File | null) {
    const problemId = id.value;
    if (!problemId || (!input && !output)) return false;
    const saved = await action.run(() => replaceTestcaseFiles(problemId, row.id, input, output));
    if (id.value !== problemId) return false;
    if (saved) {
      notify.success('测试点已保存。');
      await refresh();
    }
    return saved;
  }

  async function remove(cases: Testcase[]) {
    const problemId = id.value;
    if (!problemId || !cases.length || action.busy.value || request.error.value) return;
    batchResult.value = '';
    const confirmed = new Set<number>();
    const failed: number[] = [];
    let uncertain = false;
    await action.run(async () => {
      for (const testcase of cases) {
        if (id.value !== problemId) break;
        try {
          await deleteTestcase(problemId, testcase.id);
          confirmed.add(testcase.id);
        } catch (reason) {
          failed.push(testcase.id);
          if (!definiteFailure(reason)) {
            handleError(reason);
            uncertain = true;
            break;
          }
        }
      }
    });
    if (id.value !== problemId) return;
    selected.value = cases.filter((row) => !confirmed.has(row.id));
    await refresh();
    const pending = cases.length - confirmed.size - failed.length;
    const detail = uncertain ? '，存在未确认结果，请先查看刷新后的列表' : '';
    batchResult.value = `已删除 ${confirmed.size} 项，失败或未确认 ${failed.length} 项，未执行 ${pending} 项${detail}。`;
    if (failed.length) notify.warn(batchResult.value);
    else notify.success(batchResult.value);
  }

  async function readFile(row: Testcase, side: 'in' | 'out') {
    const problemId = id.value;
    if (!problemId) return;
    await download.run(async () => {
      const blob = await downloadTestcase(problemId, row.id, side);
      downloadBlob(
        blob,
        (side === 'in' ? row.input_file : row.output_file).split(/[\\/]/).pop() ??
          `case-${row.id}.${side}`,
      );
    });
  }

  async function exportZip() {
    const problemId = id.value;
    if (!problemId) return;
    await download.run(async () => {
      const blob = await exportTestcases(problemId);
      downloadBlob(blob, `problem-${problemId}-testcases.zip`);
    });
  }

  async function upload(files: File[], mode: 'normal' | 'append' | 'replace') {
    const problemId = id.value;
    if (!problemId || !files.length || action.busy.value || uploadNeedsRefresh.value) return;
    uploadMessage.value = '';
    uploadProgress.value = 0;
    if (mode !== 'normal') {
      const [file] = files;
      if (!file || files.length !== 1) {
        uploadMessage.value = '请选择一个 ZIP 文件。';
        notify.error(uploadMessage.value);
        return;
      }
      let uncertain = false;
      const saved = await action.run(async () => {
        try {
          await uploadTestcaseZip(problemId, mode, file);
        } catch (reason) {
          uncertain = !definiteFailure(reason);
          if (!uncertain) throw reason;
          handleError(reason);
          notify.error('上传结果未确认。请刷新并核对列表后重新选择文件。');
        }
      });
      if (id.value !== problemId) return;
      if (saved && !uncertain) {
        completedFiles.value = [...completedFiles.value, file];
        notify.success('测试点已上传。');
      }
      if (saved || uncertain) await refresh();
      uploadNeedsRefresh.value = uncertain;
      return;
    }

    let pairs: ReturnType<typeof testcasePairs>;
    try {
      pairs = testcasePairs(files);
    } catch (reason) {
      uploadMessage.value = reason instanceof Error ? reason.message : '测试点文件校验失败。';
      notify.error(uploadMessage.value);
      return;
    }
    const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
    let sort = nextSortOrder();
    const failed: string[] = [];
    let done = 0;
    await action.run(async () => {
      for (const { input, output } of pairs) {
        if (id.value !== problemId) break;
        let inputText: string;
        let outputText: string;
        try {
          inputText = decoder.decode(await input.arrayBuffer());
          outputText = decoder.decode(await output.arrayBuffer());
        } catch {
          failed.push(`${input.name}（请使用 ZIP 上传非 UTF-8 文件）`);
          done += 1;
          continue;
        }
        try {
          await createTestcase(problemId, {
            input_content: inputText,
            output_content: outputText,
            input_file: input.name,
            output_file: output.name,
            sort_order: sort,
            is_enabled: true,
          });
          sort += 1;
          if (id.value === problemId)
            completedFiles.value = [...completedFiles.value, input, output];
        } catch (reason) {
          failed.push(input.name);
          if (!definiteFailure(reason)) {
            if (id.value === problemId) uploadNeedsRefresh.value = true;
            handleError(reason);
            break;
          }
        }
        done += 1;
        if (id.value === problemId) uploadProgress.value = Math.round((100 * done) / pairs.length);
      }
    });
    if (id.value !== problemId) return;
    if (failed.length) {
      uploadMessage.value = `失败或未确认：${failed.join('、')}。`;
      notify.error(
        uploadMessage.value,
        uploadNeedsRefresh.value ? '请刷新并核对列表后重新选择文件。' : undefined,
      );
    } else {
      notify.success('测试点已上传。');
    }
    await refresh();
  }

  function nextSortOrder() {
    return rows.value.reduce((largest, row) => Math.max(largest, row.sort_order), -1) + 1;
  }

  watch(
    id,
    () => {
      target.value = undefined;
      selected.value = [];
      preview.clear();
      request.clear();
      batchResult.value = '';
      completedFiles.value = [];
      uploadNeedsRefresh.value = false;
      void refresh();
    },
    { immediate: true },
  );

  return {
    rows,
    request,
    preview,
    action,
    download,
    selected,
    batchResult,
    uploadMessage,
    uploadProgress,
    completedFiles,
    uploadNeedsRefresh,
    edit,
    refresh,
    saveNew,
    saveUpdate,
    replace,
    remove,
    readFile,
    exportZip,
    upload,
    nextSortOrder,
  };
}
