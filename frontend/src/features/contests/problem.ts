import { useApiClient } from '@/api/client';
import { computed } from 'vue';
import { useRoute } from 'vue-router';
import { positiveId } from '@/features/submissions/progress';
import { getContest, getContestProblem, getLineup } from './api';
import { isContestContentOpen } from './contest';
import { sequence, useContestResource } from './resource';

export function useContestProblem() {
  const client = useApiClient();
  const route = useRoute();
  const id = computed(() => positiveId(route.params.contestId));
  const seq = computed(() => sequence(route.params.seq));
  const contest = useContestResource(id, () =>
    id.value ? getContest(id.value, client) : undefined,
  );
  const key = computed(() => `${id.value}:${seq.value}`);
  const problem = useContestResource(key, () => {
    const contestId = id.value;
    const display = seq.value;
    if (contestId !== undefined && display !== undefined)
      return getContestProblem(contestId, display, client);
  });
  const lineup = useContestResource(id, () => (id.value ? getLineup(id.value, client) : undefined));
  const counts = computed(() => lineup.data.value?.find((row) => row.display_seq === seq.value));
  const openContent = computed(() => isContestContentOpen(contest.data.value));
  const canSubmit = computed(() => {
    const state = contest.data.value;
    return (
      !!state &&
      ((state.phase === 'running' && (state.is_registered || state.can_manage)) ||
        (state.phase === 'upcoming' && state.can_manage))
    );
  });
  return {
    id,
    seq,
    contest: contest.data,
    openContent,
    problem,
    counts,
    canSubmit,
    refreshCounts: () => lineup.reload(),
  };
}
