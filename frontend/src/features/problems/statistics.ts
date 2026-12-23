import { onScopeDispose, shallowRef, watch } from 'vue';
import { getContestProblemStatistics } from '@/features/contests/api';
import { getProblemStatistics } from './api';

const STATISTICS_INTERVAL_MS = 30_000;

function useStatisticsPolling<Key extends string | number, Data>(
  activeKey: () => Key | undefined,
  load: (key: Key) => Promise<Data>,
) {
  const data = shallowRef<Data>();
  let requestSeq = 0;
  let timer: ReturnType<typeof setInterval> | undefined;

  function stop() {
    ++requestSeq;
    clearInterval(timer);
  }

  watch(
    activeKey,
    (key) => {
      stop();
      data.value = undefined;
      if (key === undefined) return;

      async function poll(requestKey: Key) {
        const request = ++requestSeq;
        try {
          const result = await load(requestKey);
          if (request === requestSeq && activeKey() === requestKey) data.value = result;
        } catch {
          // Keep the last successful snapshot and retry on the next interval.
        }
      }

      void poll(key);
      timer = setInterval(() => void poll(key), STATISTICS_INTERVAL_MS);
    },
    { immediate: true, flush: 'sync' },
  );
  onScopeDispose(stop);
  return data;
}

export function useProblemStatistics(
  problemId: () => number,
  contestId: () => number | undefined,
  visible: () => boolean,
) {
  return useStatisticsPolling(
    () => (visible() ? `${contestId() ?? 'practice'}:${problemId()}` : undefined),
    async () => {
      const id = problemId();
      const contest = contestId();
      if (contest === undefined) return getProblemStatistics(id);
      const rows = await getContestProblemStatistics(contest);
      return rows.find((row) => row.problem_id === id);
    },
  );
}

export function useContestStatistics(contestId: () => number | undefined) {
  return useStatisticsPolling(contestId, getContestProblemStatistics);
}
