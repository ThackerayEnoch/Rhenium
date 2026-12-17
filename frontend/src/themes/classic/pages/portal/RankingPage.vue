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
  <section class="legacy-ranking-page" aria-labelledby="ranking-title">
    <header class="legacy-ranking-heading">
      <h1 id="ranking-title">用户排行榜</h1>
    </header>
    <LoadingState v-if="loading" />
    <ErrorState v-else-if="failed" />
    <EmptyState
      v-else-if="rows.length === 0"
      title="暂无排行数据"
      description="排行榜暂时没有可显示的用户。"
    />
    <template v-else>
      <div class="legacy-ranking-table-wrap">
        <table class="legacy-ranking-table">
          <thead>
            <tr>
              <th scope="col">排名</th>
              <th scope="col">用户</th>
              <th scope="col">角色</th>
              <th scope="col">已解决</th>
              <th scope="col">总提交</th>
              <th scope="col">AC</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="item in rows" :key="item.id">
              <td>{{ item.rank }}</td>
              <td>
                <RouterLink class="legacy-ranking-user" :to="`/users/${item.id}`">
                  <img
                    v-if="safeAvatarUrl(item.avatar_url)"
                    :src="safeAvatarUrl(item.avatar_url) ?? undefined"
                    alt=""
                  />
                  <span v-else class="legacy-ranking-avatar-empty" aria-hidden="true"
                    ><i class="pi pi-user"
                  /></span>
                  <span>{{ item.nickname }} <small>@{{ item.username }}</small></span>
                </RouterLink>
              </td>
              <td>
                <span v-for="role in item.roles" :key="role.code" class="legacy-role-label">{{
                  role.name
                }}</span>
              </td>
              <td>{{ item.solved_count }}</td>
              <td>{{ item.submission_count }}</td>
              <td>{{ item.ac_count }}</td>
            </tr>
          </tbody>
        </table>
      </div>
      <nav class="legacy-ranking-pagination" aria-label="排行榜分页">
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
