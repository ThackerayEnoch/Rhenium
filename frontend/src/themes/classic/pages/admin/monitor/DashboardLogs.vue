<script setup lang="ts">
import { computed } from 'vue';
import Button from 'primevue/button';
import Card from 'primevue/card';
import Tag from 'primevue/tag';
import Timeline from 'primevue/timeline';
import type { ErrorSummary, OperationLog } from '@/features/admin/monitorApi';
import { timeLabel } from '@/features/admin/monitorPresentation';
import type { MonitorPanelState } from '@/features/admin/monitorResource';
import MonitorStatus from './MonitorStatus.vue';

const { errors, operations, canManage, resolvingErrorIds } = defineProps<{
  errors?: ErrorSummary[];
  operations?: OperationLog[];
  errorState: MonitorPanelState;
  operationState: MonitorPanelState;
  diagnostic?: 'stuck' | number;
  canManage?: boolean;
  resolvingErrorIds?: Record<number, boolean>;
}>();
defineEmits<{
  error: [id: number];
  resolveError: [id: number, isResolved: boolean];
  retryErrors: [];
  retryOperations: [];
}>();

const cardPt = {
  root: {
    class:
      'min-w-0 !rounded-xl !border !border-surface-200 dark:!border-surface-800 !shadow-sm flex flex-col',
  },
  body: { class: '!p-4 sm:!p-5 flex-1 flex flex-col gap-3' },
  content: { class: '!p-0 flex-1 flex flex-col' },
};

const recentErrors = computed(() => (errors ?? []).slice(0, 50));
const recentOperations = computed(() => (operations ?? []).slice(0, 50));

function operationSeverity(item: OperationLog) {
  if (!item.is_success) return 'danger';
  if (item.op_type.endsWith('.delete')) return 'warn';
  if (item.op_type.endsWith('.create')) return 'success';
  return 'info';
}

function actorLabel(item: OperationLog) {
  return item.nickname?.trim() || item.username || `用户 #${item.user_id}`;
}

const targetTypeNames: Record<string, string> = {
  problem: '题目',
  testcase: '测试点',
  problem_case: '测试点',
  problem_testcase: '测试点',
  problem_image: '题目图片',
  contest: '比赛',
  contest_problem: '比赛题目',
  contest_notification: '比赛公告',
  contest_clarification: '比赛答疑',
  contest_image: '比赛图片',
  user: '用户',
  user_account: '用户',
  user_role: '用户角色',
  user_ip_strategy: 'IP 策略',
  online_session: '在线会话',
  role: '角色',
  role_permission: '角色权限',
  permission: '权限',
  tag: '标签',
  notice: '站点公告',
  submission: '提交',
  stuck_submissions: '全部卡住提交',
  system_config: '系统配置',
  config: '系统配置',
  system_error_log: '系统错误',
  issue: '工单',
  issue_comment: '工单评论',
  upload: '上传文件',
};

function targetLabel(item: OperationLog) {
  const explicit = item.target_label?.trim();
  if (explicit) return explicit;
  const type = item.target_type?.trim().toLowerCase();
  if (!type) return undefined;
  const displayType = targetTypeNames[type] ?? item.target_type?.trim() ?? '';
  if (item.target_id != null) return `${displayType} #${item.target_id}`;
  return displayType || undefined;
}

function markerColor(item: OperationLog) {
  const sev = operationSeverity(item);
  if (sev === 'danger') return 'bg-red-500 dark:bg-red-400';
  if (sev === 'warn') return 'bg-amber-500 dark:bg-amber-400';
  if (sev === 'success') return 'bg-emerald-500 dark:bg-emerald-400';
  return 'bg-blue-500 dark:bg-blue-400';
}
</script>

<template>
  <div class="grid min-w-0 items-stretch gap-4 xl:grid-cols-12">
    <Card id="monitor-errors" :pt="cardPt" class="xl:col-span-7" tabindex="-1">
      <template #content>
        <div class="mb-3 flex flex-wrap items-start justify-between gap-2">
          <div class="min-w-0">
            <h2 class="text-base font-semibold text-color">错误日志</h2>
            <p class="mt-0.5 text-xs text-muted-color">固定高度内部滚动 · 点击查看详情与上下文</p>
          </div>
          <Tag severity="danger" value="最近 50 条" class="!text-xs" />
        </div>

        <div
          class="h-[380px] overflow-y-auto pr-1"
          tabindex="0"
          role="region"
          aria-label="错误日志列表"
        >
          <MonitorStatus :state="errorState" label="最近错误" @retry="$emit('retryErrors')" />
          <div
            v-if="errors && !errors.length"
            class="flex h-full flex-col items-center justify-center gap-2 text-sm text-muted-color"
          >
            <i class="pi pi-check-circle text-xl text-emerald-500 opacity-70" aria-hidden="true" />
            <span>暂无错误记录</span>
          </div>
          <ul
            v-else-if="recentErrors.length"
            class="divide-y divide-surface-200/80 dark:divide-surface-800"
          >
            <li
              v-for="item in recentErrors"
              :key="item.id"
              :data-error-id="item.id"
              class="flex flex-wrap items-center justify-between gap-x-3 gap-y-2 rounded-lg px-2 py-2.5 transition-colors hover:bg-surface-50 dark:hover:bg-surface-800/50"
            >
              <div class="min-w-0 flex-1 space-y-1">
                <div class="flex flex-wrap items-center gap-2 text-xs">
                  <Tag
                    :value="item.is_resolved ? '已解决' : '未解决'"
                    :severity="item.is_resolved ? 'success' : 'warn'"
                    class="!text-xs"
                  />
                  <span class="break-words font-medium text-color">{{ item.service }}</span>
                  <span class="text-muted-color">{{ item.level }}</span>
                </div>
                <p class="truncate text-sm text-color">{{ item.message }}</p>
              </div>
              <div class="flex shrink-0 flex-wrap items-center gap-1.5">
                <time :datetime="item.created_at" class="text-xs text-muted-color tabular-nums">{{
                  timeLabel(item.created_at)
                }}</time>
                <Button
                  v-if="canManage"
                  type="button"
                  :label="item.is_resolved ? '标为未解决' : '标记已解决'"
                  :icon="item.is_resolved ? 'pi pi-replay' : 'pi pi-check'"
                  :aria-label="
                    item.is_resolved
                      ? `标记错误 ${item.id} 为未解决`
                      : `标记错误 ${item.id} 为已解决`
                  "
                  size="small"
                  :severity="item.is_resolved ? 'secondary' : 'success'"
                  text
                  class="!px-2 !py-1 !text-xs"
                  :loading="!!resolvingErrorIds?.[item.id]"
                  :disabled="!!resolvingErrorIds?.[item.id]"
                  @click="$emit('resolveError', item.id, !item.is_resolved)"
                />
                <Button
                  label="查看详情"
                  :aria-label="`查看错误 ${item.id}`"
                  size="small"
                  severity="secondary"
                  text
                  class="!px-2 !py-1 !text-xs"
                  aria-haspopup="dialog"
                  :aria-expanded="diagnostic === item.id"
                  :aria-controls="diagnostic === item.id ? 'monitor-diagnostic' : undefined"
                  @click="$emit('error', item.id)"
                />
              </div>
            </li>
          </ul>
        </div>
      </template>
    </Card>

    <Card :pt="cardPt" class="xl:col-span-5">
      <template #content>
        <div class="mb-3 flex flex-wrap items-start justify-between gap-2">
          <div class="min-w-0">
            <h2 class="text-base font-semibold text-color">重要操作</h2>
            <p class="mt-0.5 text-xs text-muted-color">管理员关键变更审计时间线</p>
          </div>
          <Tag severity="info" value="最近 50 条" class="!text-xs" />
        </div>

        <div
          class="h-[380px] overflow-y-auto pr-1"
          tabindex="0"
          role="region"
          aria-label="重要操作列表"
        >
          <MonitorStatus
            :state="operationState"
            label="最近操作"
            @retry="$emit('retryOperations')"
          />
          <div
            v-if="operations && !operations.length"
            class="flex h-full flex-col items-center justify-center gap-2 text-sm text-muted-color"
          >
            <i class="pi pi-history text-xl opacity-50" aria-hidden="true" />
            <span>暂无操作记录</span>
          </div>
          <Timeline
            v-else-if="recentOperations.length"
            :value="recentOperations"
            :pt="{
              eventOpposite: { class: '!hidden' },
              eventContent: { class: 'min-w-0 !pr-0 !pb-3.5' },
              eventConnector: { class: '!bg-surface-200 dark:!bg-surface-700' },
            }"
          >
            <template #marker="{ item }">
              <span
                class="mt-1.5 h-2.5 w-2.5 shrink-0 rounded-full ring-4 ring-surface-0 dark:ring-surface-900"
                :class="markerColor(item)"
                aria-hidden="true"
              />
            </template>
            <template #content="{ item }">
              <div class="min-w-0 space-y-1 break-words" :data-operation-id="item.id">
                <p class="text-sm font-medium text-color">{{ item.summary ?? item.op_type }}</p>
                <p
                  v-if="targetLabel(item)"
                  class="inline-flex max-w-full items-center gap-1 rounded-md border border-surface-200/90 bg-surface-50 px-2 py-0.5 text-xs font-medium text-color dark:border-surface-700 dark:bg-surface-800/70"
                >
                  <i class="pi pi-tag text-[10px] text-primary" aria-hidden="true" />
                  <span class="truncate">{{ targetLabel(item) }}</span>
                </p>
                <div class="flex flex-wrap items-center gap-1.5 text-xs text-muted-color">
                  <Tag :value="item.op_type" :severity="operationSeverity(item)" class="!text-xs" />
                  <span>
                    {{ actorLabel(item) }} ·
                    {{ item.is_success ? '成功' : '失败' }}
                  </span>
                </div>
                <time
                  :datetime="item.created_at"
                  class="block text-xs text-muted-color tabular-nums"
                >
                  {{ timeLabel(item.created_at) }}
                </time>
              </div>
            </template>
          </Timeline>
        </div>
      </template>
    </Card>
  </div>
</template>
