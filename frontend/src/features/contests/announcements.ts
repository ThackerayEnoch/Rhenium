import { useApiClient } from '@/api/client';
import { computed, shallowRef, watch } from 'vue';
import { getPublicProfile } from '@/features/portal/api';
import { getAnnouncements } from './api';
import { useContestResource } from './resource';

export function useContestAnnouncements(contestId: () => number) {
  const client = useApiClient();
  const result = useContestResource(
    computed(contestId),
    () => getAnnouncements(contestId(), client),
    15000,
    { pauseWhenHidden: true, foregroundMinGapMs: 3000 },
  );
  const authors = shallowRef(new Map<number, string>());
  const ids = computed(() => [...new Set(result.data.value?.map(({ author_id }) => author_id))]);
  watch(
    ids,
    async (authorIds, _, onCleanup) => {
      let current = true;
      onCleanup(() => {
        current = false;
      });
      const saved = new Map(
        authorIds.flatMap((id) => {
          const name = authors.value.get(id);
          return name ? [[id, name] as const] : [];
        }),
      );
      authors.value = saved;
      for (const id of authorIds) {
        if (saved.has(id)) continue;
        try {
          const profile = await getPublicProfile(id, client);
          if (!current) return;
          if (profile.nickname) authors.value = new Map(authors.value).set(id, profile.nickname);
        } catch {
          if (!current) return;
          // Keep the author value empty when no public nickname is available.
        }
      }
    },
    { flush: 'sync' },
  );
  return { ...result, authors };
}
