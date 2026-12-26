<template>
  <Panel>
    <template #header>
      <div class="flex justify-between items-center text-2xl font-bold text-blue-500">
        <span>{{ contestId ? '编辑比赛' : copyFrom ? '复制比赛' : '创建比赛' }}</span>
      </div>
    </template>
    <Divider />
    <p v-if="loading" role="status">正在加载比赛数据</p>
    <Button v-if="error" label="重试" @click="load" />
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
          <label for="contest-start" class="text-gray-500"
            ><span class="text-red-500">*</span> 开始时间</label
          >
          <DatePicker
            input-id="contest-start"
            v-model="startTime"
            :invalid="canEditCore && scheduleIssue?.field === 'start'"
            @update:model-value="invalidDateText.start = false"
            @input="onDateInput('start', $event)"
            @blur="invalidDateText.start && (startTime = null)"
            dateFormat="yy/mm/dd"
            showTime
            hourFormat="24"
            class="mt-2 w-full"
            :disabled="!canEditCore"
          />
        </div>
        <div class="flex flex-col">
          <label for="contest-end" class="text-gray-500"
            ><span class="text-red-500">*</span> 结束时间</label
          >
          <DatePicker
            input-id="contest-end"
            v-model="endTime"
            :invalid="canEditCore && scheduleIssue?.field === 'end'"
            @update:model-value="invalidDateText.end = false"
            @input="onDateInput('end', $event)"
            @blur="invalidDateText.end && (endTime = null)"
            dateFormat="yy/mm/dd"
            showTime
            hourFormat="24"
            class="mt-2 w-full"
            :disabled="!canEditCore"
          />
        </div>
      </div>
      <p
        v-if="canEditCore && scheduleIssue"
        aria-live="polite"
        class="mt-2 text-red-700 dark:text-red-300"
      >
        {{ scheduleIssue.message }}
      </p>
      <div class="mt-4 flex flex-col space-y-2 w-fit">
        <label class="text-gray-500"><span class="text-red-500">*</span> 比赛题目</label>
        <Button
          severity="secondary"
          label="点击编辑比赛题目"
          :disabled="!canEditCore"
          id="contest-lineup"
          @click="lineupDialog = true"
        />
      </div>
      <div id="contest-languages" tabindex="-1" class="flex flex-col space-y-2 mt-4">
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
              formatLanguageName(option.name)
            }}</label>
          </div>
        </div>
      </div>
      <div class="mt-6 max-w-4xl space-y-4">
        <div class="grid grid-cols-1 gap-4 md:grid-cols-3">
          <div class="flex flex-col">
            <label class="text-gray-500">
              <span class="text-red-500">*</span> 比赛权限
              <i
                class="ml-1 fa-regular fa-circle-question text-blue-500 cursor-pointer"
                v-tooltip.top="
                  '公开：比赛可见时，登录用户都能看到比赛，并可在结束前直接报名。\n私有：比赛可见时，仅参赛名单上的用户和比赛管理人员能看到。管理员添加参赛者，不开放自行报名。\n保护：比赛可见时，登录用户都能看到比赛概要。名单上的用户可直接参赛，其他用户需在结束前输入密码报名。'
                "
              ></i>
            </label>
            <Select
              aria-label="比赛权限"
              v-model="accessMode"
              :options="accessOptions"
              optionLabel="label"
              optionValue="value"
              class="mt-2 w-full"
              :disabled="!canEditCore"
            />
          </div>
          <div v-if="accessMode === 'protected'" class="flex flex-col">
            <label for="contest-password" class="text-gray-500">
              <span v-if="!hasSavedPassword || changingPassword" class="text-red-500">*</span>
              比赛密码
            </label>
            <div
              v-if="hasSavedPassword && !changingPassword"
              class="mt-2 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-surface-200 bg-surface-50 px-3 py-1.5 dark:border-surface-700 dark:bg-surface-800/50"
            >
              <span
                class="inline-flex items-center gap-1.5 text-sm font-medium text-emerald-700 dark:text-emerald-400"
              >
                <i class="pi pi-lock text-xs" aria-hidden="true" />
                已设置密码
              </span>
              <Button
                type="button"
                label="更改比赛密码"
                icon="pi pi-key"
                size="small"
                severity="secondary"
                outlined
                :disabled="!canEditCore"
                @click="openPasswordChange"
              />
            </div>
            <div v-else class="mt-2 flex items-center gap-2">
              <InputText
                id="contest-password"
                v-model="password"
                type="password"
                autocomplete="new-password"
                class="min-w-0 flex-1"
                :placeholder="hasSavedPassword ? '请输入新的比赛密码' : '请设置比赛密码'"
                :disabled="!canEditCore"
              />
              <Button
                v-if="hasSavedPassword"
                type="button"
                label="取消更改"
                size="small"
                severity="secondary"
                text
                class="shrink-0"
                @click="cancelPasswordChange"
              />
            </div>
            <p
              v-if="contestId && detail?.access_mode === 'protected' && !detail.has_password"
              class="mt-1.5 text-xs text-amber-600 dark:text-amber-400"
            >
              当前保护比赛尚未设置密码，请设置密码后再保存。
            </p>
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
      <div v-if="canEditCore" class="mt-6">
        <Button
          label="高级设置"
          severity="secondary"
          :aria-controls="advancedId"
          :aria-expanded="advancedExpanded"
          :icon="advancedExpanded ? 'pi pi-chevron-down' : 'pi pi-chevron-right'"
          @click="advancedExpanded = !advancedExpanded"
        />
        <div v-show="advancedExpanded" :id="advancedId">
          <div class="flex flex-col mt-4">
            <label for="contest-hide-admin" class="text-gray-500"
              ><span class="text-red-500">*</span> 是否在排行榜中隐藏管理人员</label
            >
            <ToggleSwitch v-model="hideAdmin" input-id="contest-hide-admin" class="mt-2" />
          </div>
          <div class="flex flex-col space-y-2 mt-4">
            <label class="text-gray-500">
              协助用户(可为空)
              <i
                class="ml-1 fa-regular fa-circle-question text-blue-500 cursor-pointer"
                v-tooltip.top="'与其他用户共同管理比赛'"
              ></i>
            </label>
            <MultiSelect
              v-model="collaboratorIds"
              input-id="contest-collaborators"
              :options="collaboratorOptions"
              optionLabel="nickname"
              optionValue="user_id"
              placeholder="选择协助用户..."
              class="w-full max-w-sm mt-2"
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
        </div>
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
                id="contest-roster"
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
            </div>
          </div>
        </div>
      </div>
      <Button
        v-if="canEditCore || canManage"
        :label="canEditCore ? '保存' : '保存名单'"
        @click="saveAndReturn"
        :loading="action.busy.value"
        :disabled="resolving.busy.value || resolvingCollaborators.busy.value || upload.busy.value"
        icon="pi pi-check"
        class="w-full mt-4"
      />
      <div v-if="canManage && !canEditCore" class="p-3 mt-4 bg-blue-50 rounded">
        当前账号可管理参赛名单，但没有修改比赛设置的权限。
      </div>
    </template>
  </Panel>

  <ContestLineupDialog v-if="canEditCore" v-model:visible="lineupDialog" :lineup="lineup" />
</template>

<script setup lang="ts">
import { nextTick, onScopeDispose, ref, useId } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { MdEditor } from 'md-editor-v3';
import 'md-editor-v3/lib/style.css';
import Avatar from 'primevue/avatar';
import Button from 'primevue/button';
import Checkbox from 'primevue/checkbox';
import DatePicker from 'primevue/datepicker';
import Divider from 'primevue/divider';
import InputGroup from 'primevue/inputgroup';
import InputText from 'primevue/inputtext';
import MultiSelect from 'primevue/multiselect';
import Panel from 'primevue/panel';
import Select from 'primevue/select';
import Textarea from 'primevue/textarea';
import ToggleSwitch from 'primevue/toggleswitch';
import vTooltip from 'primevue/tooltip';
import CustomToggleButton from '../user/CustomToggleButton.vue';
import { useAdminContestForm } from '@/features/admin/contestForm';
import ContestLineupDialog from './ContestLineupDialog.vue';
import { renderContestMarkdown } from '@/features/contests/markdown';
import { formatLanguageName } from '@/features/submissions/languageDisplay';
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
  invalidDateText,
  changeDateText,
  scheduleIssue,
  saveField,
  accessMode,
  password,
  changingPassword,
  hasSavedPassword,
  startPasswordChange,
  cancelPasswordChange,
  visible,
  hideAdmin,
  languageIds,
  lineup,
  collaboratorIds,
  collaboratorOptions,
  collaboratorInput,
  resolvingCollaborators,
  resolveCollaborators,
  participantOptions,
  participantIds,
  rosterLoaded,
  resetParticipants,
  participantInput,
  languages,
  action,
  canEditCore,
  canManage,
  resolveParticipants,
  resolving,
  upload,
  uploadImages,
  load,
  save,
  createdId,
} = form;
const accessOptions = [
  { label: '公开比赛', value: 'public' },
  { label: '私有比赛', value: 'private' },
  { label: '保护比赛', value: 'protected' },
];
const lineupDialog = ref(false);
const advancedExpanded = ref(false);
const advancedId = useId();
const editorId = `admin-contest-description-${useId()}`;
onScopeDispose(registerMarkdownPreview(editorId, renderContestMarkdown));

function onDateInput(field: 'start' | 'end', event: Event) {
  if (event.target instanceof HTMLInputElement) changeDateText(field, event.target.value);
}

async function openPasswordChange() {
  startPasswordChange();
  await nextTick();
  document.getElementById('contest-password')?.focus();
}

async function saveAndReturn() {
  if (await save()) {
    if (createdId.value) void router.replace({ name: 'AdminContests' });
  } else if (action.error.value) {
    if (saveField.value === 'collaborators') advancedExpanded.value = true;
    await nextTick();
    if (saveField.value) document.getElementById(`contest-${saveField.value}`)?.focus();
  }
}
</script>

<style scoped>
:deep(.p-panel-content-wrapper) {
  min-width: 0;
}
</style>
