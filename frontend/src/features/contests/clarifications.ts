import { isAuthHandled } from '@/api/errors';
import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, onScopeDispose, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { useAuthSession } from '@/features/auth/injection';
import { positiveId } from '@/features/submissions/progress';
import {
  createClarification,
  getClarification,
  getLineup,
  listClarifications,
  replyClarification,
  type Contest,
} from './api';
import { contestError, sequence, useContestResource } from './resource';

export function useClarifications(contest: () => Contest) {
  const client = useApiClient();
  const route = useRoute();
  const router = useRouter();
  const auth = useAuthSession();
  const notify = useNotify();
  const account = computed(() => auth.state.user?.id);
  const threadId = computed(() => positiveId(route.params.threadId));
  const creating = computed(() => !threadId.value && route.query.compose === '1');
  const status = computed(() => sequence(route.query.status));
  const problemSeq = computed(() => sequence(route.query.problem_seq));
  const title = ref('');
  const content = ref('');
  const problem = ref<number>();
  const sending = ref(false);
  const sendError = ref('');
  const list = useContestResource(
    computed(() => `${contest().id}/${status.value}/${problemSeq.value}`),
    async () => {
      const id = contest().id;
      const user = account.value;
      if (!user || !contest().is_registered) return undefined;
      const rows = await listClarifications(
        id,
        {
          status: status.value,
          problem_seq: problemSeq.value,
        },
        client,
      );
      // The same API also serves staff. Participant views use the owner's threads.
      return rows.filter((row) => row.user_id === user && row.contest_id === id);
    },
    15000,
  );
  const detail = useContestResource(
    computed(() => `${contest().id}/${threadId.value}`),
    () => {
      const id = threadId.value;
      const user = account.value;
      if (!id || !user || !contest().is_registered) return undefined;
      return getClarification(contest().id, id, client).then((result) =>
        result.thread.user_id === user ? result : undefined,
      );
    },
    10000,
  );
  const lineup = useContestResource(
    computed(() => contest().id),
    () => getLineup(contest().id, client),
  );
  const canCompose = computed(() => contest().is_registered && contest().phase === 'running');
  const canReply = computed(
    () =>
      canCompose.value && detail.data.value !== undefined && detail.data.value.thread.status !== 2,
  );
  const listTarget = computed(() => ({
    name: 'Clarifications',
    params: { contestId: contest().id },
    query: { status: status.value, problem_seq: problemSeq.value },
  }));

  function filter(key: 'status' | 'problem_seq', value: number | undefined) {
    void router.push({ ...listTarget.value, query: { ...listTarget.value.query, [key]: value } });
  }

  let revision = 0;
  function resetComposer() {
    revision += 1;
    title.value = '';
    content.value = '';
    problem.value = undefined;
    sending.value = false;
    sendError.value = '';
  }
  watch([account, threadId, creating], resetComposer, { flush: 'sync' });
  onScopeDispose(resetComposer);

  async function send() {
    if (sending.value || !account.value || !content.value.trim()) return;
    const id = contest().id;
    const existing = threadId.value;
    if (creating.value ? !canCompose.value || !title.value.trim() : !existing || !canReply.value)
      return;
    const request = revision;
    sending.value = true;
    sendError.value = '';
    try {
      if (existing) {
        const message = await replyClarification(id, existing, content.value, client);
        if (request !== revision) return;
        const current = detail.data.value;
        if (current && !current.messages.some(({ id: messageId }) => messageId === message.id)) {
          detail.data.value = { ...current, messages: [...current.messages, message] };
        }
        content.value = '';
        await detail.reload();
      } else {
        const result = await createClarification(
          id,
          {
            title: title.value.trim(),
            content: content.value,
            problem_seq: problem.value,
          },
          client,
        );
        if (request !== revision) return;
        await router.replace({
          name: 'Clarification',
          params: { contestId: id, threadId: result.thread.id },
          query: listTarget.value.query,
        });
      }
      if (account.value) void list.reload();
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      if (request === revision) {
        sendError.value = contestError(reason);
        notify.error(sendError.value);
      }
    } finally {
      if (request === revision) sending.value = false;
    }
  }
  return {
    threadId,
    creating,
    status,
    problemSeq,
    title,
    content,
    problem,
    sending,
    sendError,
    list,
    detail,
    lineup,
    canCompose,
    canReply,
    listTarget,
    filter,
    send,
  };
}
