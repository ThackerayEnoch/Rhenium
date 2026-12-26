import { useApiClient } from '@/api/client';
import { computed, ref } from 'vue';
import { getLineup } from '@/features/contests/api';
import type { ContestWrite } from './contestApi';
import { useAdminQuery } from './requests';

type LineupEntry = ContestWrite['problems'][number];
export type ContestProblemChoice = { id: number; title: string };

function validLimit(value: number | null | undefined, min: number, max: number) {
  return value == null || (Number.isInteger(value) && value >= min && value <= max);
}

export function useContestLineup(sourceId?: number) {
  const client = useApiClient();
  const problems = ref<LineupEntry[]>([]);
  const chosenTitles = new Map<number, string>();
  const sourceTitles = useAdminQuery(() =>
    sourceId === undefined ? Promise.resolve([]) : getLineup(sourceId, client),
  );

  const sourceTitleMap = computed(() => {
    const map = new Map<number, string>();
    for (const problem of sourceTitles.data.value ?? []) {
      map.set(problem.problem_id, problem.title);
    }
    return map;
  });

  function hydrate(entries: LineupEntry[]) {
    chosenTitles.clear();
    sourceTitles.clear();
    problems.value = entries.map((entry) => ({ ...entry }));
  }

  function title(id: number) {
    return chosenTitles.get(id) ?? sourceTitleMap.value.get(id) ?? '';
  }

  function loadTitles() {
    if (
      sourceId === undefined ||
      sourceTitles.data.value !== undefined ||
      sourceTitles.loading.value
    )
      return Promise.resolve();
    return sourceTitles.load();
  }

  function replaceSelection(selection: ContestProblemChoice[]) {
    const selected = new Map(selection.map(({ id, title }) => [id, title]));
    const existing = new Set(problems.value.map(({ problem_id }) => problem_id));
    const retained = problems.value
      .filter(({ problem_id }) => selected.has(problem_id))
      .sort((left, right) => left.display_seq - right.display_seq);
    const added = [];
    for (const [id, name] of selected) {
      if (name) chosenTitles.set(id, name);
      if (!existing.has(id)) added.push({ problem_id: id });
    }
    problems.value = [...retained, ...added].map((problem, display_seq) => ({
      ...problem,
      display_seq,
    }));
  }

  function validate() {
    const entries = problems.value;
    if (entries.length < 1 || entries.length > 52) return '比赛需选择 1 至 52 道题目。';
    const ids = new Set<number>();
    const sequences = new Set<number>();
    for (const entry of entries) {
      const { problem_id, display_seq, time_limit_ms, memory_limit_mb, stack_limit_mb } = entry;
      if (
        ids.has(problem_id) ||
        sequences.has(display_seq) ||
        !Number.isInteger(display_seq) ||
        display_seq < 0 ||
        display_seq >= entries.length
      )
        return '比赛题目不得重复，题号须从 0 连续排列且不能重复。';
      ids.add(problem_id);
      sequences.add(display_seq);
      const label = `题目 ${problem_id}：`;
      if (!validLimit(time_limit_ms, 100, 30000))
        return `${label}时间限制须为 100 至 30000 ms 的整数，或留空继承。`;
      if (!validLimit(memory_limit_mb, 16, 2048))
        return `${label}内存限制须为 16 至 2048 MiB 的整数，或留空继承。`;
      if (!validLimit(stack_limit_mb, 16, 2048))
        return `${label}栈限制须为 16 至 2048 MiB 的整数，或留空继承。`;
    }
    return '';
  }

  function remove(id: number) {
    const removed = problems.value.find((entry) => entry.problem_id === id);
    if (!removed) return;
    problems.value = problems.value.filter((entry) => entry !== removed);
    for (const entry of problems.value) {
      if (entry.display_seq > removed.display_seq) entry.display_seq -= 1;
    }
  }

  return {
    problems,
    hydrate,
    title,
    replaceSelection,
    validate,
    remove,
    loadTitles,
  };
}
