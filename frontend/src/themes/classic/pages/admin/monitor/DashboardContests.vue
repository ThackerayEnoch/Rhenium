<script setup lang="ts">
import Card from 'primevue/card';
import type { MonitorOverview } from '@/features/admin/monitorApi';
import { duration, quantity, timeLabel } from '@/features/admin/monitorPresentation';

defineProps<{ contests: MonitorOverview['active_contests']; total: number }>();
</script>

<template>
  <Card class="min-w-0">
    <template #title>
      <h2 class="flex items-center gap-2 text-lg">
        <i class="pi pi-trophy text-amber-500" aria-hidden="true" /> 活跃比赛
      </h2>
    </template>
    <template #content>
      <p v-if="!contests">比赛列表不可用</p>
      <p v-else-if="!contests.length" class="text-sm text-muted-color">暂无进行中比赛</p>
      <template v-else>
        <p class="mb-2 text-sm text-muted-color">
          运营汇总 · 共 {{ quantity(total, '场')
          }}<template v-if="total > contests.length"
            >，目前显示 {{ contests.length }} 场（最多 20 场）</template
          >
        </p>
        <ul
          tabindex="0"
          aria-label="进行中比赛列表"
          class="max-h-64 divide-y divide-surface-200 overflow-y-auto pr-1 dark:divide-surface-700"
        >
          <li v-for="contest in contests" :key="contest.contest_id" class="space-y-1 py-3">
            <h3 class="break-words font-medium">{{ contest.title }}</h3>
            <p class="text-sm">
              结束时间 {{ timeLabel(contest.end_time) }} · 采样时剩余
              {{ duration(contest.remaining_secs) }}
            </p>
            <p class="text-sm text-muted-color">
              处理中 {{ quantity(contest.pending_submissions, '份') }} · 管理员未读答疑
              {{ quantity(contest.unread_clarifications, '条') }}
            </p>
          </li>
        </ul>
      </template>
    </template>
  </Card>
</template>
