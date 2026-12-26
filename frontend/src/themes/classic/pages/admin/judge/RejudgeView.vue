<template>
  <div class="mx-auto flex w-full max-w-6xl flex-col gap-5 pb-8 pt-2 md:px-4">
    <ConfirmDialog group="admin-rejudge" />

    <!-- Header -->
    <header class="flex flex-wrap items-center justify-between gap-3">
      <div class="flex items-center gap-3">
        <span
          class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-amber-500/10 text-amber-600 dark:bg-amber-400/15 dark:text-amber-400"
          aria-hidden="true"
        >
          <i class="pi pi-replay text-lg" />
        </span>
        <div>
          <h1 class="text-xl font-semibold tracking-tight text-color md:text-2xl">提交重判</h1>
          <p class="text-xs text-muted-color">
            按卡住状态、单次提交、题目或比赛维度重新派发评测任务
          </p>
        </div>
      </div>
      <Tag
        v-if="result"
        :severity="result.outcome.failed_count > 0 ? 'warn' : 'success'"
        :value="`上次执行：影响 ${result.outcome.total_count} 条 · 失败 ${result.outcome.failed_count} 条`"
        class="!text-xs tabular-nums"
      />
    </header>

    <!-- 卡住提交重判 -->
    <Card :pt="stuckCardPt">
      <template #content>
        <div class="flex flex-wrap items-start justify-between gap-3">
          <div class="flex min-w-0 items-start gap-3">
            <span
              class="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-red-500/10 text-red-600 dark:bg-red-400/15 dark:text-red-400"
              aria-hidden="true"
            >
              <i class="pi pi-exclamation-triangle text-base" />
            </span>
            <div class="min-w-0">
              <div class="flex flex-wrap items-center gap-2">
                <h2 class="text-base font-semibold text-color">重判所有卡住提交</h2>
                <Tag
                  v-if="mayViewMonitor && stuckSubmissions.data.value !== undefined"
                  :severity="stuckSubmissions.data.value.length > 0 ? 'warn' : 'success'"
                  :value="
                    stuckSubmissions.data.value.length >= 50
                      ? '当前至少 50 条卡住'
                      : `当前 ${stuckSubmissions.data.value.length} 条卡住`
                  "
                  class="!text-xs tabular-nums"
                />
              </div>
              <p class="mt-0.5 text-xs text-muted-color">
                自动筛选长时间停留在等待、编译或评测中的提交（排除仍在活跃心跳的评测任务）并批量重新入队。
              </p>
            </div>
          </div>
          <Button
            v-if="mayViewMonitor"
            type="button"
            icon="pi pi-refresh"
            label="刷新检测"
            severity="secondary"
            text
            size="small"
            :loading="stuckSubmissions.loading.value"
            @click="stuckSubmissions.load()"
          />
        </div>

        <div class="mt-4 flex flex-wrap items-end gap-3">
          <div class="w-full sm:w-56">
            <label
              for="rejudge-stuck-threshold"
              class="mb-1.5 block text-xs font-medium text-muted-color"
            >
              判定卡住时长阈值
            </label>
            <Select
              input-id="rejudge-stuck-threshold"
              v-model="stuckThresholdSecs"
              :options="stuckThresholdOptions"
              option-label="label"
              option-value="value"
              class="w-full"
              :disabled="!mayRejudgeStuck || rejudgeLoading"
            />
          </div>
          <Button
            type="button"
            label="重判所有卡住提交"
            icon="pi pi-replay"
            severity="danger"
            :disabled="!mayRejudgeStuck || rejudgeLoading"
            :loading="rejudgeLoading"
            @click="confirmStuck"
          />
        </div>
        <p v-if="!mayRejudgeStuck" class="mt-2 text-xs text-muted-color">
          需要具备全局题目与竞赛管理权限才可执行全部卡住提交重判。
        </p>
      </template>
    </Card>

    <div class="grid gap-5 lg:grid-cols-2">
      <!-- 单提交重判 -->
      <Card :pt="cardPt">
        <template #content>
          <div class="mb-4">
            <h2 class="text-base font-semibold text-color">提交重判</h2>
            <p class="mt-0.5 text-xs text-muted-color">针对单个提交 ID 重新评测</p>
          </div>
          <div class="flex flex-wrap items-end gap-3">
            <div class="min-w-0 flex-1">
              <label
                for="rejudge-submit-id"
                class="mb-1.5 block text-xs font-medium text-muted-color"
              >
                提交 ID
              </label>
              <InputText
                id="rejudge-submit-id"
                v-model="submitId"
                aria-label="提交 ID"
                placeholder="请输入提交 ID"
                class="w-full"
              />
            </div>
            <Button
              type="button"
              label="开始提交重判"
              icon="pi pi-replay"
              severity="danger"
              :loading="rejudgeLoading"
              :disabled="!submission || rejudgeLoading"
              @click="confirmSubmission"
            />
          </div>
        </template>
      </Card>

      <!-- 题目重判 -->
      <Card :pt="cardPt">
        <template #content>
          <div class="mb-4">
            <h2 class="text-base font-semibold text-color">题目重判</h2>
            <p class="mt-0.5 text-xs text-muted-color">重判指定题目的练习提交，可选含竞赛提交</p>
          </div>
          <div class="flex flex-wrap items-end gap-3">
            <div class="min-w-0 flex-1">
              <label
                for="rejudge-problem-select"
                class="mb-1.5 block text-xs font-medium text-muted-color"
              >
                选择题目（支持内部 ID / 展示编号 / 标题搜索）
              </label>
              <Select
                inputId="rejudge-problem-select"
                v-model="selectedStandaloneProblem"
                :options="standaloneProblemOptions"
                optionLabel="label"
                optionValue="id"
                aria-label="选择题目"
                placeholder="输入题目 ID、展示编号（如 2522）或标题搜索"
                class="w-full"
                filter
                filterPlaceholder="输入内部 ID / 展示编号 / 标题"
                :showClear="true"
                :loading="standaloneProblemLoading"
                @filter="filterStandaloneProblems($event.value)"
              >
                <template #option="slotProps">
                  <div class="flex min-w-0 items-center gap-2">
                    <span class="shrink-0 font-mono text-xs text-muted-color tabular-nums">
                      #{{ slotProps.option.id }}
                    </span>
                    <Tag
                      v-if="
                        slotProps.option.display_id &&
                        slotProps.option.display_id !== String(slotProps.option.id)
                      "
                      :value="`展示 ${slotProps.option.display_id}`"
                      severity="secondary"
                      class="!py-0.5 !text-[11px]"
                    />
                    <span class="truncate font-medium">{{ slotProps.option.title }}</span>
                  </div>
                </template>
              </Select>
            </div>
            <Button
              type="button"
              label="开始题目重判"
              icon="pi pi-replay"
              severity="danger"
              :disabled="!problem || rejudgeLoading"
              :loading="rejudgeLoading"
              @click="confirmProblem"
            />
          </div>
          <label
            v-if="mayIncludeContest"
            for="rejudge-include-contest"
            class="mt-3 inline-flex cursor-pointer items-center gap-2 text-sm text-color"
          >
            <Checkbox v-model="includeContest" inputId="rejudge-include-contest" binary />
            <span>包括竞赛提交</span>
          </label>
        </template>
      </Card>
    </div>

    <!-- 整场比赛重判 -->
    <Card :pt="cardPt">
      <template #content>
        <div class="mb-4">
          <h2 class="text-base font-semibold text-color">比赛整场重判</h2>
          <p class="mt-0.5 text-xs text-muted-color">重判指定比赛下的全部提交并重算榜单</p>
        </div>
        <div class="grid gap-3 md:grid-cols-3 md:items-end">
          <div class="md:col-span-2">
            <label class="mb-1.5 block text-xs font-medium text-muted-color">选择比赛</label>
            <Select
              v-model="selectedContest"
              :options="contestOptions"
              optionLabel="title"
              optionValue="id"
              aria-label="整场比赛"
              :disabled="!mayManageContests"
              placeholder="请选择比赛"
              class="w-full"
              filter
              :showClear="true"
              @filter="filterContests($event.value)"
              :loading="contestLoading"
            >
              <template #option="slotProps">
                <div class="flex items-center gap-2">
                  <span class="font-medium">{{ slotProps.option.title }}</span>
                  <span class="text-xs text-muted-color tabular-nums"
                    >#{{ slotProps.option.id }}</span
                  >
                </div>
              </template>
            </Select>
          </div>
          <Button
            type="button"
            label="开始比赛重判"
            icon="pi pi-replay"
            severity="danger"
            :disabled="!selectedContest || rejudgeLoading"
            :loading="rejudgeLoading"
            class="w-full"
            @click="confirmContest"
          />
        </div>
      </template>
    </Card>

    <!-- 比赛题目重判 -->
    <Card :pt="cardPt">
      <template #content>
        <div class="mb-4">
          <h2 class="text-base font-semibold text-color">比赛题目重判</h2>
          <p class="mt-0.5 text-xs text-muted-color">仅重判某场比赛中的指定赛题提交</p>
        </div>
        <div class="grid gap-3 md:grid-cols-4 md:items-end">
          <div class="md:col-span-2">
            <label class="mb-1.5 block text-xs font-medium text-muted-color">选择比赛</label>
            <Select
              v-model="selectedProblemContest"
              :options="problemContestOptions"
              optionLabel="title"
              optionValue="id"
              aria-label="赛题所在比赛"
              :disabled="!mayManageContests"
              :loading="problemContestLoading"
              class="w-full"
              filter
              @filter="filterProblemContests($event.value)"
              :showClear="true"
              placeholder="请选择比赛"
            />
          </div>
          <div>
            <label class="mb-1.5 block text-xs font-medium text-muted-color">选择题目</label>
            <Select
              v-model="selectedProblem"
              :options="problems"
              optionLabel="title"
              optionValue="problem_id"
              aria-label="比赛题目"
              :disabled="!selectedProblemContest"
              :placeholder="selectedProblemContest ? '请选择题目' : '请先选择比赛'"
              class="w-full"
              :loading="problemLoading"
            />
          </div>
          <Button
            type="button"
            label="开始赛题重判"
            icon="pi pi-replay"
            severity="danger"
            :disabled="!selectedProblem || rejudgeLoading"
            :loading="rejudgeLoading"
            class="w-full"
            @click="confirmContestProblem"
          />
        </div>
      </template>
    </Card>
  </div>
</template>

<script setup lang="ts">
import Button from 'primevue/button';
import Card from 'primevue/card';
import Checkbox from 'primevue/checkbox';
import ConfirmDialog from 'primevue/confirmdialog';
import InputText from 'primevue/inputtext';
import Select from 'primevue/select';
import Tag from 'primevue/tag';
import { useConfirm } from 'primevue/useconfirm';
import { useRejudge } from '@/features/admin/rejudge';
import type { RejudgeScope } from '@/features/admin/problemApi';

const {
  mayManageContests,
  mayIncludeContest,
  mayRejudgeStuck,
  mayViewMonitor,
  selectedContest,
  selectedProblemContest,
  selectedProblem,
  selectedStandaloneProblem,
  submitId,
  submission,
  problem,
  includeContest,
  stuckThresholdSecs,
  stuckSubmissions,
  standaloneProblems,
  standaloneProblemOptions,
  contests,
  problemContests,
  problems: lineup,
  action,
  result,
  run,
  contestOptions,
  problemContestOptions,
  filterContests,
  filterProblemContests,
  filterStandaloneProblems,
} = useRejudge();

const { loading: standaloneProblemLoading } = standaloneProblems;
const { loading: contestLoading } = contests;
const { loading: problemContestLoading } = problemContests;
const { data: problems, loading: problemLoading } = lineup;
const { busy: rejudgeLoading } = action;
const confirm = useConfirm();

const stuckThresholdOptions = [
  { label: '超过 5 分钟（300 秒）', value: 300 },
  { label: '超过 10 分钟（600 秒）', value: 600 },
  { label: '超过 30 分钟（1800 秒）', value: 1800 },
  { label: '超过 1 小时（3600 秒）', value: 3600 },
];

const cardPt = {
  root: {
    class: 'min-w-0 !rounded-xl !border !border-surface-200 dark:!border-surface-800 !shadow-sm',
  },
  body: { class: '!p-5' },
  content: { class: '!p-0' },
};

const stuckCardPt = {
  root: {
    class: 'min-w-0 !rounded-xl !border !border-amber-300/80 dark:!border-amber-700/60 !shadow-sm',
  },
  body: { class: '!p-5' },
  content: { class: '!p-0' },
};

function confirmScope(body: RejudgeScope, label: string) {
  confirm.require({
    group: 'admin-rejudge',
    header: '确认重判',
    message: `确定重判${label}？受影响的提交将重新排队评测。`,
    icon: 'pi pi-exclamation-triangle',
    acceptLabel: '确认重判',
    rejectLabel: '取消',
    acceptProps: { severity: 'danger' },
    rejectProps: { severity: 'secondary', text: true },
    accept: () => void run(body),
  });
}

function confirmStuck() {
  const mins = Math.round(stuckThresholdSecs.value / 60);
  confirmScope(
    { scope: 'stuck', threshold_secs: stuckThresholdSecs.value },
    `超过 ${mins} 分钟仍处于等待/评测中的全部卡住提交`,
  );
}

function confirmContest() {
  const id = selectedContest.value;
  if (id) confirmScope({ scope: 'contest', contest_id: id }, `比赛 #${id} 的全部提交`);
}

function confirmContestProblem() {
  const contestId = selectedProblemContest.value;
  const problemIdValue = selectedProblem.value;
  if (contestId && problemIdValue) {
    confirmScope(
      { scope: 'contest_problem', contest_id: contestId, problem_id: problemIdValue },
      `比赛 #${contestId} 的题目 #${problemIdValue}`,
    );
  }
}

function confirmSubmission() {
  const id = submission.value;
  if (id) confirmScope({ scope: 'submission', submit_id: id }, `提交 #${id}`);
}

function confirmProblem() {
  const id = problem.value;
  const include = mayIncludeContest.value && includeContest.value;
  if (id) {
    confirmScope(
      { scope: 'problem', problem_id: id, include_contest: include },
      `题目 #${id} 的${include ? '练习与竞赛提交' : '练习提交'}`,
    );
  }
}
</script>
