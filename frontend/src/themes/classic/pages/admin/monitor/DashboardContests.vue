<script setup lang="ts">
import Button from 'primevue/button';
import Card from 'primevue/card';
import Tag from 'primevue/tag';
import type { MonitorOverview } from '@/features/admin/monitorApi';
import { duration, quantity, timeLabel } from '@/features/admin/monitorPresentation';

defineProps<{ contests: MonitorOverview['active_contests']; total?: number }>();
defineEmits<{ openClarifications: [contest: { contest_id: number; title: string }] }>();

const cardPt = {
  root: {
    class:
      'min-w-0 !rounded-xl !border !border-surface-200 dark:!border-surface-800 !shadow-sm flex flex-col',
  },
  body: { class: '!p-4 sm:!p-5 flex-1 flex flex-col gap-3' },
  content: { class: '!p-0 flex-1 flex flex-col' },
};
</script>

<template>
  <Card :pt="cardPt">
    <template #content>
      <div class="mb-3 flex flex-wrap items-start justify-between gap-2">
        <div class="min-w-0">
          <h2 class="text-base font-semibold text-color">活跃比赛</h2>
          <p v-if="contests?.length" class="mt-0.5 text-xs text-muted-color">
            点击比赛直接打开答疑 · 共 {{ quantity(total, '场')
            }}<template v-if="total != null && total > contests.length"
              >，目前显示 {{ contests.length }} 场（最多 20 场）</template
            >
          </p>
          <p v-else class="mt-0.5 text-xs text-muted-color">进行中赛事与实时待办</p>
        </div>
        <Tag
          :severity="(total ?? 0) > 0 ? 'info' : 'secondary'"
          :value="quantity(total, '场')"
          class="!text-xs tabular-nums"
        />
      </div>

      <p v-if="!contests" class="text-sm text-muted-color">比赛列表不可用</p>
      <div
        v-else-if="!contests.length"
        class="flex flex-1 flex-col items-center justify-center gap-2 rounded-xl border border-dashed border-surface-200 py-10 text-center text-sm text-muted-color dark:border-surface-800"
      >
        <i class="pi pi-trophy text-xl opacity-50" aria-hidden="true" />
        <span>暂无进行中比赛</span>
      </div>
      <ul
        v-else
        tabindex="0"
        aria-label="进行中比赛列表"
        class="max-h-[340px] space-y-2.5 overflow-y-auto pr-1"
      >
        <li
          v-for="contest in contests"
          :key="contest.contest_id"
          class="group rounded-xl border border-surface-200/90 bg-surface-50/70 p-3 transition-all hover:border-primary/40 hover:bg-surface-50 hover:shadow-sm dark:border-surface-800 dark:bg-surface-800/40 dark:hover:border-primary/50 dark:hover:bg-surface-800/70"
        >
          <div class="flex flex-wrap items-start justify-between gap-2">
            <button
              type="button"
              class="min-w-0 flex-1 break-words text-left text-sm font-semibold text-color transition-colors hover:text-primary"
              :aria-label="`打开比赛 ${contest.title} 答疑`"
              @click="
                $emit('openClarifications', {
                  contest_id: contest.contest_id,
                  title: contest.title,
                })
              "
            >
              {{ contest.title }}
            </button>
            <Tag
              :severity="
                contest.remaining_secs != null && contest.remaining_secs < 1800 ? 'warn' : 'success'
              "
              :value="`余 ${duration(contest.remaining_secs)}`"
              class="shrink-0 !text-xs tabular-nums"
            />
          </div>
          <p class="mt-1.5 text-xs text-muted-color tabular-nums">
            结束时间 {{ timeLabel(contest.end_time) }}
          </p>
          <div class="mt-2.5 flex flex-wrap items-center justify-between gap-2">
            <div class="flex flex-wrap gap-1.5">
              <Tag
                :severity="(contest.pending_submissions ?? 0) > 0 ? 'info' : 'secondary'"
                :value="`处理中 ${quantity(contest.pending_submissions, '份')}`"
                class="!text-xs tabular-nums"
              />
              <Tag
                :severity="(contest.unread_clarifications ?? 0) > 0 ? 'warn' : 'secondary'"
                :value="`管理员未读答疑 ${quantity(contest.unread_clarifications, '条')}`"
                class="!text-xs tabular-nums"
              />
            </div>
            <Button
              type="button"
              label="答疑"
              icon="pi pi-comments"
              :severity="(contest.unread_clarifications ?? 0) > 0 ? 'warn' : 'secondary'"
              :outlined="(contest.unread_clarifications ?? 0) === 0"
              size="small"
              class="!px-2.5 !py-1 !text-xs"
              :aria-label="`打开 ${contest.title} 的答疑框`"
              @click="
                $emit('openClarifications', {
                  contest_id: contest.contest_id,
                  title: contest.title,
                })
              "
            />
          </div>
        </li>
      </ul>
    </template>
  </Card>
</template>
