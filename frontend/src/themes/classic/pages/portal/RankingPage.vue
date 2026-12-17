<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { RouterLink, useRoute, useRouter } from 'vue-router';
import Button from 'primevue/button';
import { getRanking, safeAvatarUrl, type RankingPage as Ranking } from '@/features/portal/api';
import EmptyState from '@/shared/EmptyState.vue';
import ErrorState from '@/shared/ErrorState.vue';
import LoadingState from '@/shared/LoadingState.vue';

const route = useRoute();
const router = useRouter();
const rows = ref<Ranking['items']>([]);
const total = ref(0);
const pageSize = 20;
const loading = ref(true);
const failed = ref(false);
const page = computed(() => {
  const value = Number(route.query.page ?? 1);
  return Number.isSafeInteger(value) && value > 0 ? value : 1;
});
const totalPages = computed(() => Math.max(1, Math.ceil(total.value / pageSize)));

async function loadRanking() {
  loading.value = true;
  failed.value = false;
  try {
    const result = await getRanking(page.value, pageSize);
    rows.value = result.items;
    total.value = result.total;
    if (result.total > 0 && page.value > Math.ceil(result.total / pageSize)) {
      await router.replace({
        query: { ...route.query, page: String(Math.ceil(result.total / pageSize)) },
      });
    }
  } catch {
    failed.value = true;
  } finally {
    loading.value = false;
  }
}

watch(
  () => route.query.page,
  () => void loadRanking(),
  { immediate: true },
);

function goToPage(nextPage: number) {
  if (nextPage < 1 || nextPage > totalPages.value || nextPage === page.value) return;
  void router.push({ query: { ...route.query, page: String(nextPage) } });
}
</script>

<template>
  <section class="rounded-lg bg-surface-card p-8 shadow-sm" aria-labelledby="ranking-title">
    <header class="mb-6 border-b border-surface pb-4">
      <h1 id="ranking-title" class="m-0 text-3xl font-bold text-surface-900">用户排行榜</h1>
    </header>
    <LoadingState v-if="loading" />
    <ErrorState v-else-if="failed" />
    <EmptyState
      v-else-if="rows.length === 0"
      title="暂无排行数据"
      description="排行榜暂时没有可显示的用户。"
    />
    <template v-else>
      <div class="overflow-x-auto">
        <table class="w-full border-collapse text-left">
          <thead>
            <tr>
              <th
                class="border-b border-surface px-4 py-3 font-semibold text-surface-700"
                scope="col"
              >
                排名
              </th>
              <th
                class="border-b border-surface px-4 py-3 font-semibold text-surface-700"
                scope="col"
              >
                用户
              </th>
              <th
                class="border-b border-surface px-4 py-3 font-semibold text-surface-700"
                scope="col"
              >
                角色
              </th>
              <th
                class="border-b border-surface px-4 py-3 font-semibold text-surface-700"
                scope="col"
              >
                已解决
              </th>
              <th
                class="border-b border-surface px-4 py-3 font-semibold text-surface-700"
                scope="col"
              >
                总提交
              </th>
              <th
                class="border-b border-surface px-4 py-3 font-semibold text-surface-700"
                scope="col"
              >
                AC
              </th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="item in rows" :key="item.id">
              <td class="border-b border-surface px-4 py-3 text-surface-700">{{ item.rank }}</td>
              <td class="border-b border-surface px-4 py-3 text-surface-700">
                <RouterLink
                  class="flex items-center gap-2 text-inherit no-underline"
                  :to="`/users/${item.id}`"
                >
                  <img
                    class="h-8 w-8 rounded-full object-cover"
                    v-if="safeAvatarUrl(item.avatar_url)"
                    :src="safeAvatarUrl(item.avatar_url) ?? undefined"
                    alt=""
                  />
                  <span
                    v-else
                    class="grid h-8 w-8 place-items-center rounded-full bg-surface-100 text-surface-500"
                    aria-hidden="true"
                    ><i class="pi pi-user"
                  /></span>
                  <span>{{ item.nickname }} <small>@{{ item.username }}</small></span>
                </RouterLink>
              </td>
              <td>
                <span
                  v-for="role in item.roles"
                  :key="role.code"
                  class="mr-1 inline-flex rounded bg-primary-50 px-2 py-1 text-sm text-primary"
                  >{{ role.name }}</span
                >
              </td>
              <td class="border-b border-surface px-4 py-3 text-surface-700">
                {{ item.solved_count }}
              </td>
              <td class="border-b border-surface px-4 py-3 text-surface-700">
                {{ item.submission_count }}
              </td>
              <td class="border-b border-surface px-4 py-3 text-surface-700">
                {{ item.ac_count }}
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <nav class="mt-6 flex items-center justify-between gap-4" aria-label="排行榜分页">
        <Button
          label="上一页"
          severity="secondary"
          :disabled="page <= 1 || loading"
          @click="goToPage(page - 1)"
        />
        <span>第 {{ page }} / {{ totalPages }} 页 · 共 {{ total }} 人</span>
        <Button
          label="下一页"
          severity="secondary"
          :disabled="page >= totalPages || loading"
          @click="goToPage(page + 1)"
        />
      </nav>
    </template>
    <Button v-if="failed" label="重试" severity="secondary" text @click="loadRanking" />
  </section>
</template>
