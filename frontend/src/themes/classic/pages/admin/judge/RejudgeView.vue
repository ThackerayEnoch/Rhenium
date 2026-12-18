<template>
  <div class="container mx-auto p-2 pl-0 space-y-8">
    <ConfirmDialog />
    <p v-if="searchError || actionError" role="alert">{{ searchError || actionError }}</p>
    <p v-if="result" role="status">
      影响提交 {{ result.outcome.total_count }} 条，派发失败 {{ result.outcome.failed_count }} 条。
    </p>
    <!-- 整场比赛重判 -->
    <Card class="shadow-lg">
      <template #title> 比赛整场重判 </template>
      <template #content>
        <div class="grid grid-cols-3 gap-4 items-end">
          <div class="col-span-2">
            <label class="block text-sm font-medium mb-2">选择比赛</label>
            <!-- 比赛选择部分添加filter -->
            <Dropdown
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
                <div class="flex items-center">
                  <span class="font-medium">{{ slotProps.option.title }}</span>
                  <span class="ml-2 text-gray-500 text-sm">#{{ slotProps.option.id }}</span>
                </div>
              </template>
            </Dropdown>
          </div>
          <Button
            label="开始比赛重判"
            severity="danger"
            @click="confirmContest"
            :disabled="!selectedContest || rejudgeLoading"
            class="h-[42px]"
            :loading="rejudgeLoading"
          />
        </div>
      </template>
    </Card>

    <!-- 比赛题目重判 -->
    <Card class="shadow-lg">
      <template #title> 比赛题目重判 </template>
      <template #content>
        <div class="grid grid-cols-4 gap-4 items-end">
          <div class="col-span-2">
            <label class="block text-sm font-medium mb-2">选择比赛</label>
            <!-- 题目关联比赛选择 -->
            <Dropdown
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
            <label class="block text-sm font-medium mb-2">选择题目</label>
            <Dropdown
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
            label="开始题目重判"
            severity="danger"
            @click="confirmContestProblem"
            :disabled="!selectedProblem || rejudgeLoading"
            class="h-[42px]"
            :loading="rejudgeLoading"
          />
        </div>
      </template>
    </Card>

    <!-- 单提交重判 -->
    <Card class="shadow-lg">
      <template #title> 提交重判 </template>
      <template #content>
        <div class="flex gap-4 items-end">
          <div class="flex-1">
            <label class="block text-sm font-medium mb-2">提交ID</label>
            <InputText
              v-model="submitId"
              aria-label="提交 ID"
              placeholder="请输入提交ID"
              class="w-full"
            />
          </div>
          <Button
            label="开始提交重判"
            :loading="rejudgeLoading"
            severity="danger"
            @click="confirmSubmission"
            :disabled="!submission || rejudgeLoading"
            class="h-[42px]"
          />
        </div>
      </template>
    </Card>
    <Card class="shadow-lg">
      <template #title>题目重判</template>
      <template #content>
        <div class="flex gap-4 items-end">
          <div class="flex-1">
            <label for="rejudge-problem-id" class="block text-sm font-medium mb-2">题目ID</label>
            <InputText
              id="rejudge-problem-id"
              v-model="problemId"
              placeholder="请输入题目ID"
              class="w-full"
            />
            <label
              v-if="mayIncludeContest"
              for="rejudge-include-contest"
              class="flex gap-2 items-center mt-2"
            >
              <Checkbox v-model="includeContest" inputId="rejudge-include-contest" binary />
              包括竞赛提交
            </label>
          </div>
          <Button
            label="开始题目重判"
            severity="danger"
            :disabled="!problem || rejudgeLoading"
            :loading="rejudgeLoading"
            class="h-[42px]"
            @click="confirmProblem"
          />
        </div>
      </template>
    </Card>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue';
import Button from 'primevue/button';
import Card from 'primevue/card';
import Checkbox from 'primevue/checkbox';
import ConfirmDialog from 'primevue/confirmdialog';
import Dropdown from 'primevue/dropdown';
import InputText from 'primevue/inputtext';
import { useConfirm } from 'primevue/useconfirm';
import { useRejudge } from '@/features/admin/rejudge';
import type { RejudgeScope } from '@/features/admin/problemApi';

const {
  mayManageContests,
  mayIncludeContest,
  selectedContest,
  selectedProblemContest,
  selectedProblem,
  submitId,
  problemId,
  submission,
  problem,
  includeContest,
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
} = useRejudge();
const { loading: contestLoading } = contests;
const { loading: problemContestLoading } = problemContests;
const { data: problems, loading: problemLoading } = lineup;
const { busy: rejudgeLoading, error: actionError } = action;
const searchError = computed(
  () => contests.error.value || problemContests.error.value || lineup.error.value,
);
const confirm = useConfirm();

function confirmScope(body: RejudgeScope, label: string) {
  confirm.require({
    header: '确认重判',
    message: `重判${label}？受影响的提交将重新排队。`,
    acceptLabel: '重判',
    rejectLabel: '取消',
    accept: () => void run(body),
  });
}

function confirmContest() {
  const id = selectedContest.value;
  if (id) confirmScope({ scope: 'contest', contest_id: id }, `比赛 #${id} 的全部提交`);
}

function confirmContestProblem() {
  const contestId = selectedProblemContest.value;
  const problemId = selectedProblem.value;
  if (contestId && problemId)
    confirmScope(
      { scope: 'contest_problem', contest_id: contestId, problem_id: problemId },
      `比赛 #${contestId} 的题目 #${problemId}`,
    );
}

function confirmSubmission() {
  const id = submission.value;
  if (id) confirmScope({ scope: 'submission', submit_id: id }, `提交 #${id}`);
}

function confirmProblem() {
  const id = problem.value;
  const include = mayIncludeContest.value && includeContest.value;
  if (id)
    confirmScope(
      { scope: 'problem', problem_id: id, include_contest: include },
      `题目 #${id} 的${include ? '练习与竞赛提交' : '练习提交'}`,
    );
}
</script>

<style scoped>
.container {
  max-width: 1200px;
}

.p-card-title {
  @apply text-xl font-bold text-gray-800 border-b-2 border-gray-100 pb-3 mb-4;
}

.p-button {
  @apply transition-colors duration-200;
}
</style>
