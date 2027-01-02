import { useApiClient } from '@/api/client';
import { computed, onScopeDispose, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { ApiError, isAuthHandled } from '@/api/errors';
import { useAuthSession } from '@/features/auth/injection';
import { positiveId } from '@/features/submissions/progress';
import { getContest, joinContest, type Contest } from './api';
import { contestError, useContestResource } from './resource';

export function isContestContentOpen(contest: Contest | undefined): boolean {
  return (
    !!contest &&
    (contest.can_manage ||
      (contest.phase !== 'upcoming' &&
        (contest.is_registered || (contest.phase === 'ended' && contest.access_mode === 'public'))))
  );
}

export function useContest() {
  const client = useApiClient();
  const route = useRoute();
  const router = useRouter();
  const auth = useAuthSession();
  const id = computed(() => positiveId(route.params.contestId));
  const overview = useContestResource(id, () =>
    id.value ? getContest(id.value, client) : undefined,
  );
  const password = ref('');
  const joining = ref(false);
  const joinFailure = ref('');
  const authenticated = computed(() => auth.state.status === 'authenticated');
  const offerJoin = computed(
    () => overview.data.value?.can_join && !overview.data.value.can_manage,
  );
  const phase = computed(() => overview.data.value?.phase);
  const openContent = computed(() => isContestContentOpen(overview.data.value));

  function login() {
    void router.push({ name: 'Login', query: { redirect: route.fullPath } });
  }

  let joinRevision = 0;
  function clearJoin() {
    joinRevision += 1;
    joining.value = false;
    password.value = '';
    joinFailure.value = '';
  }
  watch([id, () => auth.state.user?.id], clearJoin, { flush: 'sync' });
  onScopeDispose(clearJoin);

  async function join() {
    if (!id.value || !offerJoin.value || joining.value) return;
    if (!authenticated.value) {
      login();
      return;
    }
    const contestId = id.value;
    const revision = ++joinRevision;
    joining.value = true;
    joinFailure.value = '';
    try {
      await joinContest(
        contestId,
        overview.data.value?.has_password ? { password: password.value } : {},
        client,
      );
      if (revision !== joinRevision) return;
      password.value = '';
      await overview.reload();
      return revision === joinRevision;
    } catch (reason) {
      if (revision !== joinRevision || isAuthHandled(reason)) return;
      if (reason instanceof ApiError && reason.code === 'CONTEST_ALREADY_REGISTERED') {
        password.value = '';
        await overview.reload();
      } else {
        joinFailure.value = contestError(reason);
      }
    } finally {
      if (revision === joinRevision) joining.value = false;
    }
  }
  return {
    ...overview,
    id,
    phase,
    openContent,
    offerJoin,
    joining,
    joinFailure,
    password,
    join,
    login,
    authenticated,
  };
}
