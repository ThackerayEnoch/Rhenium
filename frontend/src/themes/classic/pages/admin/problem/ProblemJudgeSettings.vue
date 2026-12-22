<template>
  <div class="flex justify-between mt-6 items-center text-2xl font-bold text-blue-500">
    <span
      v-tooltip="
        '1. 普通判题：选手程序读取题目标准输入文件，执行代码逻辑得到选手输出，对比题目标准输出文件内容得到判题结果\n2. 特殊判题：题目要求的输出结果可能不唯一，允许不同结果存在，所以需要一个特殊程序读取标准输出、选手输出和标准输入，进行对比得出最终判题结果\n3. 交互判题：交互程序的标准输出通过交互通道写到选手程序标准输入，选手程序的标准输出通过交互通道写到交互程序的标准输入，两者需要刷新输出缓冲区'
      "
      >判题模式 <i class="ml-1 fa-regular fa-circle-question"></i
    ></span>
  </div>
  <div class="p-4">
    <div class="flex items-center gap-4 mt-4">
      <div class="flex items-center gap-2">
        <RadioButton
          :model-value="draft.judge_mode"
          inputId="judgeMode1"
          name="judgeMode"
          value="default"
          @update:model-value="changeMode"
        />
        <label for="judgeMode1">普通判题</label>
      </div>
      <div class="flex items-center gap-2">
        <RadioButton
          :model-value="draft.judge_mode"
          inputId="judgeMode2"
          name="judgeMode"
          value="spj"
          @update:model-value="changeMode"
        />
        <label for="judgeMode2">特殊判题</label>
      </div>
      <div class="flex items-center gap-2">
        <RadioButton
          :model-value="draft.judge_mode"
          inputId="judgeMode3"
          name="judgeMode"
          value="interactive"
          @update:model-value="changeMode"
        />
        <label for="judgeMode3">交互判题</label>
      </div>
    </div>
    <div v-if="hasChecker" class="mt-4">
      <Button
        id="problem-checker"
        :aria-describedby="saveError ? 'problem-checker-error' : undefined"
        @click="judgeCodeDialogVisible = true"
        :label="draft.judge_mode === 'spj' ? '添加/编辑特殊判题代码' : '添加/编辑交互判题代码'"
        icon="pi pi-pencil"
        severity="info"
      />
      <p
        v-if="saveError"
        id="problem-checker-error"
        role="alert"
        class="mt-2 text-red-700 dark:text-red-300"
      >
        {{ saveError }}
      </p>
      <span v-if="isCompiled" class="ml-4 text-green-500 flex items-center">
        <i class="pi pi-check-circle mr-2"></i>
        编译成功
      </span>
    </div>
  </div>
  <div
    v-if="!hasChecker"
    class="flex justify-between mt-6 items-center text-2xl font-bold text-blue-500"
  >
    <span v-tooltip="'测试点评测评模式。'"
      >评测数据 <i class="ml-1 fa-regular fa-circle-question"></i
    ></span>
  </div>
  <div v-if="!hasChecker" class="p-4 mt-4">
    <div class="flex items-center gap-4">
      <div class="flex items-center gap-2">
        <RadioButton
          v-model="draft.judge_case_mode"
          inputId="judgeCaseMode1"
          name="judgeCaseMode"
          value="all_cases"
        />
        <label for="judgeCaseMode1">全部评测</label>
      </div>
      <div class="flex items-center gap-2">
        <RadioButton
          v-model="draft.judge_case_mode"
          inputId="judgeCaseMode2"
          name="judgeCaseMode"
          value="fail_fast"
        />
        <label for="judgeCaseMode2">遇错停判(顺序测评)</label>
      </div>
    </div>
  </div>
  <div class="flex justify-between mt-6 items-center text-2xl font-bold text-blue-500">
    <span>其他</span>
  </div>
  <div class="p-4 mt-4 pb-0">
    <span class="text-bg-blue-500">自动移除输出数据行末的无效空格</span>
  </div>
  <div class="flex-1 p-4 pt-0 pb-0">
    <ToggleSwitch
      inputId="autoRemove"
      v-tooltip="'关闭此项可能导致选手在提交代码时因格式问题触发格式错误'"
      v-model="draft.remove_end_blank"
      aria-label="自动移除输出数据行末的无效空格"
      class="mt-4"
    />
  </div>
  <div class="p-4 mt-0 pb-0">
    <span class="text-bg-blue-500">允许查看评测点测评结果</span>
  </div>
  <div class="flex-1 p-4 pt-0">
    <ToggleSwitch
      inputId="open-case-result"
      v-model="draft.open_case_result"
      aria-label="允许查看评测点测评结果"
      class="mt-4"
    />
  </div>
  <Dialog
    v-model:visible="judgeCodeDialogVisible"
    :header="draft.judge_mode === 'spj' ? '编辑特殊判题(SPJ)代码' : '编辑交互判题代码'"
    :modal="true"
    :style="{ width: '50vw' }"
  >
    <div class="p-4 flex flex-col gap-4">
      <div>
        <label class="pl-0 font-bold"><span class="text-red-500">*</span> 判题代码 </label>
        <CodeMirror
          :model-value="draft.spj_code ?? ''"
          @update:model-value="draft.spj_code = $event"
          :dark="true"
          :extensions="extensions"
          basic
          :lang="lang"
          class="w-full min-h-[400px] bg-[#282C34] mt-2"
          style="height: auto"
          :tab-size="4"
        />
      </div>
      <div>
        <label for="checker-language" class="pl-0 font-bold">编译语言</label>
        <Select
          inputId="checker-language"
          aria-label="编译语言"
          v-model="draft.spj_language"
          :options="checkerLanguageOptions"
          option-label="label"
          option-value="name"
          class="w-full mt-2"
        />
      </div>
      <p v-if="isCompiled" class="text-green-700 dark:text-green-400" role="status">
        <i class="pi pi-check-circle mr-2" aria-hidden="true"></i>编译成功
      </p>
      <pre
        v-else-if="diagnostic"
        class="max-h-60 overflow-auto whitespace-pre-wrap break-words rounded bg-gray-900 p-4 text-white"
        role="alert"
        >{{ diagnostic }}</pre>
      <div class="flex justify-end space-x-2 mt-2">
        <Button
          v-if="canCompile"
          label="编译"
          icon="pi pi-cog"
          @click="verifyChecker"
          :disabled="!draft.spj_code || !draft.spj_language"
          severity="secondary"
          :loading="isCompiling"
        />
        <Button
          label="确认"
          icon="pi pi-check"
          @click="judgeCodeDialogVisible = false"
          :disabled="isCompiling"
        />
      </div>
    </div>
  </Dialog>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue';
import CodeMirror from 'vue-codemirror6';
import { oneDark } from '@codemirror/theme-one-dark';
import { cpp } from '@codemirror/lang-cpp';
import Button from 'primevue/button';
import Dialog from 'primevue/dialog';
import RadioButton from 'primevue/radiobutton';
import Select from 'primevue/select';
import ToggleSwitch from 'primevue/toggleswitch';
import vTooltip from 'primevue/tooltip';
import type { useProblemEditor } from '@/features/admin/problemEditor';
import { formatLanguageName } from '@/features/submissions/languageDisplay';

const { editor } = defineProps<{
  saveError?: string;
  editor: Pick<
    ReturnType<typeof useProblemEditor>,
    | 'draft'
    | 'hasChecker'
    | 'changeMode'
    | 'canCompile'
    | 'compile'
    | 'verifyChecker'
    | 'isCompiled'
    | 'diagnostic'
    | 'spjLanguages'
  >;
}>();
const {
  draft,
  hasChecker,
  changeMode,
  canCompile,
  compile,
  verifyChecker,
  isCompiled,
  diagnostic,
  spjLanguages,
} = editor;
const checkerLanguageOptions = computed(() =>
  spjLanguages.value.map((language) => ({ ...language, label: formatLanguageName(language.name) })),
);
const { busy: isCompiling } = compile;
const judgeCodeDialogVisible = ref(false);
const extensions = [oneDark];
const lang = cpp();
</script>
