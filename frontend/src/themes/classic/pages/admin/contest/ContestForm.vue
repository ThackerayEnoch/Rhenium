<template>
  <Panel>
    <template #header>
      <div class="flex justify-between items-center text-2xl font-bold text-blue-500">
        <span>创建比赛</span>
      </div>
    </template>
    <Divider />
    <p
      v-if="error || action.error.value || resolving.error.value || upload.error.value"
      role="alert"
    >
      {{ error || action.error.value || resolving.error.value || upload.error.value }}
    </p>
    <p v-if="loading" role="status">正在加载比赛数据</p>
    <Button v-if="error" label="重试" @click="load" />
    <p v-if="saved" role="status">{{ saved }}</p>
    <template v-if="!loading && (!contestId || detail)">
      <div class="w-full">
        <label class="text-gray-500" for="contest-title"
          ><span class="text-red-500">*</span> 标题</label
        >
        <InputText
          id="contest-title"
          v-model="title"
          class="mt-2 w-full"
          placeholder="标题"
          :disabled="!canEditCore"
        />
      </div>
      <div class="w-full mt-6">
        <label class="text-gray-500">比赛描述</label>
        <MdEditor
          :id="editorId"
          class="prose max-w-full shadow-md mt-2"
          :model-value="description"
          :disabled="!canEditCore"
          :toolbars-exclude="['save']"
          no-mermaid
          no-katex
          no-highlight
          @on-upload-img="uploadImages"
          @update:model-value="description = $event"
        />
      </div>
      <div class="grid grid-cols-2 gap-4 mt-6">
        <div class="flex flex-col">
          <label class="text-gray-500"><span class="text-red-500">*</span> 开始时间</label>
          <DatePicker
            v-model="startTime"
            dateFormat="yy/mm/dd"
            showTime
            hourFormat="24"
            class="mt-2 w-full"
            :disabled="!canEditCore"
          />
        </div>
        <div class="flex flex-col">
          <label class="text-gray-500"><span class="text-red-500">*</span> 结束时间</label>
          <DatePicker
            v-model="endTime"
            dateFormat="yy/mm/dd"
            showTime
            hourFormat="24"
            class="mt-2 w-full"
            :disabled="!canEditCore"
          />
        </div>
      </div>
      <div class="mt-4 flex flex-col space-y-2 w-[20%]">
        <label class="text-gray-500"><span class="text-red-500">*</span> 比赛题目</label>
        <Button
          severity="secondary"
          label="点击编辑比赛题目"
          :disabled="!canEditCore"
          @click="openLineup"
        />
      </div>
      <div class="flex flex-col space-y-2 mt-4">
        <label class="text-gray-500"><span class="text-red-500">*</span> 允许提交语言:</label>
        <div class="flex flex-wrap gap-4">
          <div
            v-for="option in languages.data.value ?? []"
            :key="option.id"
            class="flex items-center mr-2 gap-2"
          >
            <Checkbox
              v-model="languageIds"
              :inputId="`language-${option.id}`"
              :value="option.id"
              :disabled="!canEditCore"
            />
            <label v-tooltip.top="option.description" :for="`language-${option.id}`">{{
              option.name
            }}</label>
          </div>
        </div>
      </div>
      <div class="mt-6 max-w-3xl space-y-4">
        <div class="grid grid-cols-3 gap-4">
          <div class="flex flex-col">
            <label class="text-gray-500">
              <span class="text-red-500">*</span> 比赛权限
              <i
                class="ml-1 fa-regular fa-circle-question text-blue-500 cursor-pointer"
                v-tooltip.top="
                  '公开模式：任何人均可参与。\n私有模式：仅允许预先设定的参与者，此比赛对非参与者不可见。\n保护模式：允许预先设定参与者，其他参与者需通过密码加入。'
                "
              ></i>
            </label>
            <Select
              v-model="accessMode"
              :options="accessOptions"
              optionLabel="label"
              optionValue="value"
              class="mt-2 w-full"
              :disabled="!canEditCore"
            />
          </div>
          <div v-if="accessMode === 'protected'" class="flex flex-col">
            <label class="text-gray-500"
              ><span v-if="!contestId || !detail?.has_password" class="text-red-500">*</span>
              密码</label
            >
            <InputText
              v-model="password"
              type="password"
              autocomplete="new-password"
              class="mt-2 w-full"
              placeholder="密码"
              :aria-description="contestId && detail?.has_password ? '留空保留原密码' : undefined"
              :disabled="!canEditCore"
            />
          </div>
          <div class="flex flex-col">
            <label class="text-gray-500"><span class="text-red-500">*</span> 用户是否可见</label>
            <CustomToggleButton
              :model-value="visible"
              true-label="是"
              false-label="否"
              class="text-sm mt-2"
              :disabled="!canEditCore"
              :aria-pressed="visible"
              aria-label="用户是否可见"
              @change="visible = !visible"
            />
          </div>
        </div>
      </div>
      <div class="flex flex-col mt-6">
        <label class="text-gray-500"
          ><span class="text-red-500">*</span> 是否在排行榜中隐藏管理人员</label
        >
        <ToggleSwitch v-model="hideAdmin" class="mt-2" :disabled="!canEditCore" />
      </div>
      <div v-if="canEditCore" class="flex flex-col space-y-2 mt-6">
        <label class="text-gray-500">
          协助用户(可为空)
          <i
            class="ml-1 fa-regular fa-circle-question text-blue-500 cursor-pointer"
            v-tooltip.top="'与其他用户共同管理比赛'"
          ></i>
        </label>
        <MultiSelect
          v-model="collaboratorIds"
          :options="collaboratorOptions"
          optionLabel="nickname"
          optionValue="user_id"
          placeholder="选择协助用户..."
          class="w-[30%] mt-2"
          aria-label="协助用户"
        >
          <template #header>
            <div class="flex items-center gap-2 p-2">
              <InputGroup>
                <InputText
                  v-model="collaboratorInput"
                  placeholder="输入完整用户名或学号..."
                  @keyup.enter="resolveCollaborators"
                  class="w-full p-2 border rounded-lg"
                />
                <Button
                  icon="pi pi-search"
                  class="!px-3"
                  @click="resolveCollaborators"
                  v-tooltip="'搜索'"
                  aria-label="搜索协助用户"
                  :loading="resolvingCollaborators.busy.value"
                />
              </InputGroup>
            </div>
            <p v-if="resolvingCollaborators.error.value" role="alert">
              {{ resolvingCollaborators.error.value }}
            </p>
            <p v-else-if="collaboratorUnmatched.length" role="status">
              未匹配：{{ collaboratorUnmatched.join('、') }}
            </p>
          </template>
          <template #option="{ option }">
            <div class="flex items-center">
              <span class="font-medium">{{ option.nickname || option.username }}</span>
              <span v-if="option.student_no" class="ml-2 text-gray-500 text-sm"
                >#{{ option.student_no }}</span
              >
            </div>
          </template>
        </MultiSelect>
      </div>
      <div
        v-if="canManage && (contestId ? rosterLoaded : accessMode !== 'public')"
        class="flex gap-4 p-0 mt-3 items-center"
      >
        <div class="space-y-2 w-full">
          <label class="block font-medium text-gray-700"
            >学生名单
            <span class="text-sm text-gray-500">（输入用户名或学号，解析后确认名单）</span></label
          >
          <div class="flex gap-4 h-64">
            <div class="flex-1">
              <Textarea
                v-model="participantInput"
                class="w-full h-full font-mono"
                placeholder="每行输入一个用户名或学号"
              />
            </div>
            <div class="flex flex-col justify-center gap-2">
              <Button
                icon="pi pi-arrow-right"
                aria-label="解析名单"
                severity="secondary"
                class="!px-3"
                v-tooltip="'解析名单'"
                :loading="resolving.busy.value"
                @click="resolveParticipants"
              />
              <Button
                icon="pi pi-replay"
                aria-label="重置名单"
                severity="secondary"
                class="!px-3"
                v-tooltip="'重置名单'"
                @click="resetParticipants"
              />
            </div>
            <div class="flex-1 bg-gray-50 rounded-lg p-4 overflow-y-auto">
              <div
                v-if="participantOptions.length === 0"
                class="text-gray-400 h-full flex items-center justify-center"
              >
                <i class="pi pi-info-circle mr-2" /><span>等待解析结果...</span>
              </div>
              <div v-else class="space-y-2">
                <label
                  v-for="user in participantOptions"
                  :key="user.user_id"
                  class="flex items-center p-3 bg-white rounded shadow-sm gap-3"
                >
                  <Checkbox v-model="participantIds" :value="user.user_id" />
                  <Avatar icon="pi pi-user" class="!bg-primary-100 !text-primary-600" />
                  <span
                    ><strong>{{ user.student_no || user.username }}</strong><br /><small>{{
                      user.nickname || '未设置昵称'
                    }}</small></span
                  >
                </label>
              </div>
              <p v-if="unmatched.length" role="status" class="text-red-600 mt-2">
                未匹配: {{ unmatched.join('、') }}
              </p>
            </div>
          </div>
        </div>
      </div>
      <Button
        v-if="canEditCore || canManage"
        :label="canEditCore ? '保存' : '保存名单'"
        @click="saveAndReturn"
        :loading="action.busy.value"
        icon="pi pi-check"
        class="w-full mt-4"
      />
      <div v-if="canManage && !canEditCore" class="p-3 mt-4 bg-blue-50 rounded">
        当前账号可管理参赛名单，但没有修改比赛设置的权限。
      </div>
      <p v-if="createdId" role="status" class="mt-3">比赛已创建，编号 {{ createdId }}。</p>
    </template>
    <div v-if="!loading && error && !detail" class="text-center text-gray-500 py-8">
      无法读取比赛配置。
    </div>
  </Panel>

  <Dialog v-model:visible="lineupDialog" header="选择题目" :modal="true" :style="{ width: '80%' }">
    <div id="functionArea">
      <div class="flex items-center space-x-5 p-4">
        <span class="relative">
          <InputText
            placeholder="输入关键词"
            v-model="lineupKeyword"
            class="p-2 w-64 rounded-md border border-gray-300"
            @keyup.enter="searchLineup"
          />
          <i
            class="pi pi-search absolute right-2 top-1/2 transform -translate-y-1/2 text-gray-400"
            role="button"
            tabindex="0"
            aria-label="搜索已选比赛题目"
            @click="searchLineup"
            @keydown.enter.prevent="searchLineup"
            @keydown.space.prevent="searchLineup"
          />
        </span>
        <button
          class="bg-blue-500 hover:bg-blue-600 text-white py-2 px-4 rounded shadow-md"
          @click="openProblemPicker"
        >
          + 添加题目
        </button>
      </div>
    </div>
    <DataTable :value="lineupRows" class="mt-2" removableSort scrollable scrollHeight="400px">
      <Column field="problem_id">
        <template #header><span class="flex-1 text-center font-bold">ID</span></template>
      </Column>
      <Column field="title">
        <template #header><span class="flex-1 text-center font-bold">标题</span></template>
        <template #body="{ data }">{{ problemTitle(data.problem_id) }}</template>
      </Column>
      <Column class="w-48">
        <template #header><span class="flex-1 text-center font-bold">题号</span></template>
        <template #body="{ data }">
          <InputNumber
            v-model="data.display_seq"
            showButtons
            buttonLayout="horizontal"
            variant="filled"
            :min="0"
            :max="lineup.length - 1"
            :allow-empty="false"
            class="w-full"
          >
            <template #incrementicon><span class="pi pi-plus" /></template>
            <template #decrementicon><span class="pi pi-minus" /></template>
          </InputNumber>
        </template>
      </Column>
      <Column field="display_seq" class="text-center" style="text-align: center" sortable>
        <template #header><span class="flex-1 text-center font-bold">实际显示题号</span></template>
        <template #body="{ data }"
          ><span
            class="flex-1 text-center"
            :class="{ 'text-red-600 font-bold': duplicateSequence(data.display_seq) }"
            >{{ sequenceLabel(data.display_seq) }}</span
          ></template
        >
      </Column>
      <Column field="difficulty">
        <template #header><span class="flex-1 text-center font-bold">难度</span></template>
        <template #body><span /></template>
      </Column>
      <Column header="时间限制 (ms)">
        <template #body="{ data }">
          <InputNumber
            v-model="data.time_limit_ms"
            :min="100"
            :max="30000"
            placeholder="继承"
            aria-label="时间限制 (ms)"
          />
        </template>
      </Column>
      <Column header="内存限制 (MiB)">
        <template #body="{ data }">
          <InputNumber
            v-model="data.memory_limit_mb"
            :min="16"
            :max="2048"
            placeholder="继承"
            aria-label="内存限制 (MiB)"
          />
        </template>
      </Column>
      <Column header="栈限制 (MiB)">
        <template #body="{ data }">
          <InputNumber
            v-model="data.stack_limit_mb"
            :min="16"
            :max="2048"
            placeholder="继承"
            aria-label="栈限制 (MiB)"
          />
        </template>
      </Column>
      <Column header="操作">
        <template #body="{ data }">
          <button
            class="bg-red-500 text-white p-1 rounded flex items-center justify-center w-12 h-8 hover:bg-red-600"
            v-tooltip.top="'删除题目'"
            aria-label="删除题目"
            @click="removeProblem(data.problem_id)"
          >
            <i class="fas fa-trash" />
          </button>
        </template>
      </Column>
    </DataTable>
    <p v-if="lineupError" role="alert">{{ lineupError }}</p>
    <Button label="保存" class="mt-4 w-full" @click="closeLineup" />
  </Dialog>

  <Dialog v-model:visible="addProblemDialog" class="mt-2" :style="{ width: '60%' }" scrollable>
    <p v-if="problemSearch.rows.error.value || problemSearch.tags.error.value" role="alert">
      {{ problemSearch.rows.error.value || problemSearch.tags.error.value }}
    </p>
    <Button
      v-if="problemSearch.rows.error.value || problemSearch.tags.error.value"
      label="重试"
      @click="problemSearch.reload"
    />
    <DataTable
      v-model:selection="selectedProblems"
      selectionMode="multiple"
      :metaKeySelection="false"
      dataKey="id"
      :value="problemSearch.rows.data.value?.items ?? []"
      stripedRows
      scrollable
      class="m-0 p-0"
      lazy
      paginator
      :rows="problemSearch.pageSize"
      :first="(problemSearch.page.value - 1) * problemSearch.pageSize"
      :totalRecords="problemSearch.rows.data.value?.total ?? 0"
      :loading="problemSearch.rows.loading.value"
      @page="problemSearch.setPage($event.page + 1)"
    >
      <template #header>
        <div class="flex justify-between items-center">
          <span class="text-xl font-bold text-surface-700 dark:text-surface-0">题目列表</span>
          <span class="text-base font-bold text-surface-400 dark:text-surface-0"
            >保存按钮在最底下</span
          >
          <div class="flex items-center space-x-2">
            <span class="relative"
              ><Select
                v-model="problemSearch.tagId.value"
                :options="problemSearch.tags.data.value ?? []"
                option-label="name"
                option-value="id"
                placeholder="请选择标签"
                class="w-[50%] md:w-40"
                filter
                showClear
                aria-label="题目标签"
            /></span>
            <span class="relative"
              ><InputText
                placeholder="输入关键词"
                class="p-2 w-64 rounded-md border border-gray-300"
                v-model="problemSearch.keyword.value"
                @keyup.enter="searchProblems" />
              <i
                class="pi pi-search absolute right-2 top-1/2 transform -translate-y-1/2 text-gray-400"
                role="button"
                tabindex="0"
                aria-label="搜索题目"
                @click="searchProblems"
                @keydown.enter.prevent="searchProblems"
                @keydown.space.prevent="searchProblems"
            /></span>
            <div class="flex items-center gap-1">
              <ToggleSwitch
                v-tooltip.top="'仅显示我创建的'"
                id="myProblems"
                v-model="problemSearch.own.value"
                :disabled="!problemSearch.canSearchOwn.value"
              />
              <label for="myProblems" class="text-gray-500">仅显示我创建的</label>
            </div>
          </div>
        </div>
      </template>
      <Column field="id" header="题目ID" />
      <Column field="title" header="标题" />
      <Column field="difficulty" header="难度"
        ><template #body><span /></template
      ></Column>
      <Column field="tags" header="标签">
        <template #body="{ data }">
          <div class="flex flex-wrap gap-2">
            <span
              v-for="tag in data.tags"
              :key="tag.id"
              :style="{ backgroundColor: tag.color ?? undefined }"
              class="inline-flex items-center text-sm font-bold rounded px-3 py-1 text-white shadow-sm transition-colors hover:brightness-110 max-w-full truncate"
              >{{ tag.name }}</span
            >
          </div>
        </template>
      </Column>
      <Column field="submission_count" header="总提交">
        <template #body="{ data }">{{ data.submission_count || 0 }}</template>
      </Column>
      <Column header="通过率">
        <template #body="{ data }">{{ passRate(data) }}%</template>
      </Column>
    </DataTable>
    <Button label="保存" class="w-full" @click="appendSelectedProblems" />
  </Dialog>
</template>

<script setup lang="ts">
import { computed, onScopeDispose, ref, useId } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { MdEditor } from 'md-editor-v3';
import 'md-editor-v3/lib/style.css';
import Avatar from 'primevue/avatar';
import Button from 'primevue/button';
import Checkbox from 'primevue/checkbox';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import DatePicker from 'primevue/datepicker';
import Dialog from 'primevue/dialog';
import Divider from 'primevue/divider';
import InputGroup from 'primevue/inputgroup';
import InputNumber from 'primevue/inputnumber';
import InputText from 'primevue/inputtext';
import MultiSelect from 'primevue/multiselect';
import Panel from 'primevue/panel';
import Select from 'primevue/select';
import Textarea from 'primevue/textarea';
import ToggleSwitch from 'primevue/toggleswitch';
import type { ProblemRow } from '@/features/admin/problemApi';
import vTooltip from 'primevue/tooltip';
import CustomToggleButton from '../user/CustomToggleButton.vue';
import { sequenceLabel } from '../../contests/presentation';
import { useAdminContestForm, useAdminContestProblemSearch } from '@/features/admin/contests';
import { renderContestMarkdown } from '@/features/contests/markdown';
import { registerMarkdownPreview } from '@/themes/classic/components/markdownPreview';

const route = useRoute();
const router = useRouter();
const contestId = route.params.contestId ? Number(route.params.contestId) : undefined;
const copyFrom = !contestId && route.query.copy ? Number(route.query.copy) : undefined;
const form = useAdminContestForm(contestId, copyFrom);
const {
  detail,
  loading,
  error,
  title,
  description,
  startTime,
  endTime,
  accessMode,
  password,
  visible,
  hideAdmin,
  languageIds,
  lineup,
  collaboratorIds,
  collaboratorOptions,
  collaboratorInput,
  collaboratorUnmatched,
  resolvingCollaborators,
  resolveCollaborators,
  problemTitle,
  setProblems,
  validateLineup,
  removeProblem,
  loadLineupTitles,
  participantOptions,
  participantIds,
  rosterLoaded,
  resetParticipants,
  saved,
  participantInput,
  unmatched,
  languages,
  action,
  canEditCore,
  canManage,
  createdId,
  resolveParticipants,
  resolving,
  upload,
  uploadImages,
  load,
  save,
} = form;
const accessOptions = [
  { label: '公开比赛', value: 'public' },
  { label: '私有比赛', value: 'private' },
  { label: '保护比赛', value: 'protected' },
];
const lineupDialog = ref(false);
const addProblemDialog = ref(false);
const lineupKeyword = ref('');
const appliedLineupKeyword = ref('');
const selectedProblems = ref<{ id: number; title: string }[]>([]);
const lineupError = ref('');
const problemSearch = useAdminContestProblemSearch();
const lineupRows = computed(() => {
  const query = appliedLineupKeyword.value;
  return lineup.value.filter((item) => {
    const title = problemTitle(item.problem_id).toLocaleLowerCase();
    return !query || `${item.problem_id} ${title}`.includes(query);
  });
});
const editorId = `admin-contest-description-${useId()}`;
onScopeDispose(registerMarkdownPreview(editorId, renderContestMarkdown));

function openLineup() {
  lineupError.value = '';
  lineupDialog.value = true;
  void loadLineupTitles();
}

function duplicateSequence(sequence: number) {
  return lineup.value.filter((item) => item.display_seq === sequence).length > 1;
}

function passRate(problem: ProblemRow) {
  if (!problem.submission_count) return '0.00';
  return ((problem.ac_count * 100) / problem.submission_count).toFixed(2);
}

function searchProblems() {
  void problemSearch.search();
}

function searchLineup() {
  appliedLineupKeyword.value = lineupKeyword.value.trim().toLocaleLowerCase();
}

function closeLineup() {
  lineupError.value = validateLineup();
  if (!lineupError.value) lineupDialog.value = false;
}

function openProblemPicker() {
  selectedProblems.value = lineup.value.map(({ problem_id }) => ({
    id: problem_id,
    title: problemTitle(problem_id),
  }));
  addProblemDialog.value = true;
  problemSearch.reload();
}

function appendSelectedProblems() {
  setProblems(selectedProblems.value);
  addProblemDialog.value = false;
}

async function saveAndReturn() {
  await save();
  if (createdId.value) void router.replace({ name: 'AdminContests' });
}
</script>

<style scoped>
:deep(.p-panel-content-wrapper) {
  min-width: 0;
}
</style>
