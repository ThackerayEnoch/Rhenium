<template>
  <div>
    <Panel>
      <template #header>
        <div class="flex justify-between items-center text-2xl font-bold text-blue-500">
          <span v-if="props.type === 'edit'"> 编辑题目 </span>
          <span v-else>创建题目</span>
        </div>
      </template>
      <Divider />
      <p v-if="viewError" role="alert">{{ viewError }}</p>
      <Button v-if="detailError" label="重试" @click="load" />
      <p v-if="detailLoading" role="status">正在加载题目</p>
      <template v-if="props.type === 'create' || detailData">
        <div class="w-full mt-2">
          <label class="text-gray-500" for="problem-title">
            <span class="text-red-500">*</span> 题目标题
          </label>
          <InputText
            id="problem-title"
            v-model="draft.title"
            class="mt-2 w-full"
            placeholder="题目标题"
          />
        </div>
        <div class="w-full mt-2">
          <label class="text-gray-500" for="problem-display-id">展示 ID</label>
          <InputText
            id="problem-display-id"
            v-model="draft.display_id"
            class="mt-2 w-full"
            placeholder="展示 ID"
          />
        </div>
        <div class="w-full mt-2 flex space-x-4">
          <div class="flex-1">
            <label class="text-gray-500"><span class="text-red-500">*</span> 时间限制(ms)</label>
            <InputNumber
              v-model="draft.time_limit_ms"
              suffix="ms"
              class="mt-2 w-full"
              placeholder="时间限制"
            />
          </div>
          <div class="flex-1">
            <label class="text-gray-500"><span class="text-red-500">*</span> 内存限制(MiB)</label>
            <InputNumber
              v-model="draft.memory_limit_mb"
              suffix="MiB"
              class="mt-2 w-full"
              placeholder="内存限制"
            />
          </div>
          <div class="flex-1">
            <label class="text-gray-500"><span class="text-red-500">*</span> 栈限制(MiB)</label>
            <InputNumber
              v-model="draft.stack_limit_mb"
              suffix="MiB"
              class="mt-2 w-full"
              placeholder="栈限制"
            />
          </div>
          <div class="flex-1" aria-hidden="true" />
        </div>
        <div class="w-full mt-6">
          <label class="text-gray-500"><span class="text-red-500">*</span> 题目描述</label>
          <MdEditor
            class="prose max-w-full shadow-md mt-2"
            @on-upload-img="uploadImages"
            :id="editorIds.description"
            :toolbars-exclude="['save']"
            no-mermaid
            no-katex
            no-highlight
            :model-value="draft.description ?? ''"
            @update:model-value="draft.description = $event"
          />
        </div>
        <div class="w-full mt-8">
          <label class="text-gray-500"><span class="text-red-500">*</span> 输入描述</label>
          <MdEditor
            class="prose max-w-full shadow-md max-h-[250px] mt-2"
            @on-upload-img="uploadImages"
            :id="editorIds.input"
            :toolbars-exclude="['save']"
            no-mermaid
            no-katex
            no-highlight
            :model-value="draft.input_desc ?? ''"
            @update:model-value="draft.input_desc = $event"
          />
        </div>
        <div class="w-full mt-8">
          <label class="text-gray-500"><span class="text-red-500">*</span> 输出描述</label>
          <MdEditor
            class="prose max-w-full shadow-md max-h-[250px] mt-2"
            @on-upload-img="uploadImages"
            :id="editorIds.output"
            :toolbars-exclude="['save']"
            no-mermaid
            no-katex
            no-highlight
            :model-value="draft.output_desc ?? ''"
            @update:model-value="draft.output_desc = $event"
          />
        </div>
        <div class="w-full mt-8">
          <label class="text-gray-500"> 提示</label>
          <MdEditor
            class="prose max-w-full shadow-md max-h-[250px] mt-2"
            @on-upload-img="uploadImages"
            :id="editorIds.hint"
            :toolbars-exclude="['save']"
            no-mermaid
            no-katex
            no-highlight
            :model-value="draft.hint ?? ''"
            @update:model-value="draft.hint = $event"
          />
        </div>
        <div class="mt-6 flex space-x-3 justify-start max-w-3xl">
          <div class="flex-1 min-w-[200px]">
            <label class="text-gray-500"> 可见性</label>
            <Select
              suffix="ms"
              v-model="draft.visibility"
              :options="authOptions"
              aria-label="可见性"
              optionLabel="label"
              optionValue="value"
              class="mt-2 w-full"
            />
          </div>
          <div class="flex-1 min-w-[200px]" aria-hidden="true" />
          <div class="flex-1 flex flex-col justify-center min-w-[200px]">
            <label for="share" class="text-gray-500 block">代码是否可分享</label>
            <ToggleSwitch inputId="share" v-model="draft.code_share" class="mt-4" />
          </div>
        </div>
        <div class="flex flex-col space-y-2 mt-4">
          <label class="text-gray-500"><span class="text-red-500">*</span> 允许提交语言:</label>
          <div class="flex flex-wrap gap-4">
            <div
              v-for="option in languageOptions"
              :key="option.id"
              class="flex items-center mr-2 gap-2"
            >
              <Checkbox
                v-model="draft.language_ids"
                :inputId="option.id.toString()"
                :value="option.id"
              />
              <label v-tooltip.top="option.description" :for="option.id.toString()">{{
                option.name
              }}</label>
            </div>
          </div>
        </div>
        <div class="flex flex-col space-y-2 mt-4">
          <label class="text-gray-500"> 题目标签:</label>
          <div class="flex flex-wrap gap-4">
            <div class="flex flex-wrap gap-2">
              <template v-for="tag in tags" :key="tag.id">
                <span
                  :style="{ backgroundColor: tag.color ?? undefined }"
                  class="inline-flex items-center text-sm font-medium rounded px-3 py-1 text-white shadow-sm max-w-full gap-1"
                >
                  <span class="truncate">{{ tag.name }}</span>
                  <button
                    @click="removeProblemTag(tag.id)"
                    :aria-label="`移除标签 ${tag.name}`"
                    class="flex items-center justify-center w-5 h-5 text-white/80 hover:text-white transition-colors duration-150"
                  >
                    <svg
                      xmlns="http://www.w3.org/2000/svg"
                      class="w-4 h-4"
                      fill="none"
                      viewBox="0 0 24 24"
                      stroke="currentColor"
                    >
                      <path
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        stroke-width="2"
                        d="M6 18L18 6M6 6l12 12"
                      />
                    </svg>
                  </button>
                </span>
              </template>
              <button
                @click="onTagDialogOpen"
                class="flex items-center px-3 py-1 rounded bg-green-100 text-green-700 border border-green-300 hover:bg-green-200 ml-2"
              >
                添加标签
              </button>
            </div>
          </div>
        </div>
        <div class="flex justify-between mt-6 items-center text-2xl font-bold text-blue-500">
          <span v-tooltip="'题目样例：请最好不要超过2个题目样例，题面样例不纳入评测数据。 '"
            >题面样例<i class="ml-1 fa-regular fa-circle-question"></i
          ></span>
        </div>
        <div class="p-4">
          <div
            v-for="(sample, index) in draft.examples"
            :key="sampleKey(sample)"
            class="mb-4 border border-gray-300"
          >
            <!-- 样例头部 -->
            <div
              class="flex justify-between items-center border-b border-gray-300 bg-gray-100 pb-4"
            >
              <span class="p-4 pb-2 font-bold text-lg">样例 {{ index + 1 }}</span>
              <div class="flex items-center gap-2">
                <Button @click="removeSample(index)" severity="danger" class="p-4 pb-2 pl-6 pr-6"
                  >删除</Button
                >
              </div>
            </div>

            <!-- 样例输入输出区域 -->
            <div v-if="!collapsed.has(sample)" class="flex space-x-4 mt-8 pl-4 mb-4">
              <div class="w-1/2">
                <FloatLabel>
                  <label :for="`sample-input-${index}`" class="block text-sm font-semibold"
                    ><span class="text-red-500">*</span> 样例输入</label
                  >
                  <Textarea
                    :id="`sample-input-${index}`"
                    v-model="sample.input"
                    class="w-full p-2 border rounded"
                    rows="5"
                  />
                </FloatLabel>
              </div>
              <div class="w-1/2">
                <FloatLabel>
                  <label :for="`sample-output-${index}`" class="block text-sm font-semibold"
                    ><span class="text-red-500">*</span> 样例输出</label
                  >
                  <Textarea
                    :id="`sample-output-${index}`"
                    v-model="sample.output"
                    class="w-full p-2 border rounded"
                    rows="5"
                  />
                </FloatLabel>
              </div>
            </div>
            <Button
              @click="toggleSample(sample)"
              severity="secondary"
              class="w-full p-4 pb-2 pl-6 pr-6"
            >
              {{ collapsed.has(sample) ? '展开' : '折叠' }}
            </Button>
          </div>
          <Button @click="addSample" class="w-full mb-4">添加样例</Button>
        </div>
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
              @click="judgeCodeDialogVisible = true"
              :label="
                draft.judge_mode === 'spj' ? '添加/编辑特殊判题代码' : '添加/编辑交互判题代码'
              "
              icon="pi pi-pencil"
              severity="info"
            />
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
        <div>
          <Button
            label="保存"
            @click="save"
            :loading="isSaving"
            :disabled="!canSave"
            icon="pi pi-check"
            class="w-full mt-4"
          />
        </div>
      </template>
    </Panel>
  </div>
  <!-- 新增的判题代码Dialog -->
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
          :options="spjLanguages"
          option-label="name"
          option-value="name"
          class="w-full mt-2"
        />
      </div>
      <div class="flex justify-end space-x-2 mt-2">
        <Button
          v-if="canCompile"
          label="编译"
          icon="pi pi-cog"
          @click="compileJudgeCode"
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
  <!-- 编译错误 Dialog -->
  <Dialog
    v-model:visible="compileErrorDialogVisible"
    header="编译错误"
    :modal="true"
    :style="{ width: '60vw' }"
  >
    <div class="p-4 bg-gray-900 text-white rounded">
      <pre class="whitespace-pre-wrap break-words">{{ diagnostic }}</pre>
    </div>
  </Dialog>
  <Dialog v-model:visible="tagDialogVisible" header="标签管理" :modal="true" class="min-w-[360px]">
    <!-- 搜索与新建区域 -->
    <div class="space-y-4 p-4">
      <div class="flex gap-2">
        <InputText v-model="searchText" placeholder="搜索标签..." class="flex-1" />
        <Button
          v-if="canCreateTag"
          aria-label="新建标签"
          icon="pi pi-plus"
          @click="showCreate = !showCreate"
          class="!px-3 !py-2 rounded-lg transition-all hover:bg-gray-100 dark:hover:bg-gray-700"
        />
      </div>

      <!-- 新建标签表单 -->
      <div v-if="showCreate && canCreateTag" class="space-y-3 border-t pt-4">
        <InputText v-model="newTagName" placeholder="新标签名称" class="w-full !text-sm" />
        <div class="flex flex-wrap gap-2">
          <div
            v-for="(color, index) in colorPalette"
            :key="index"
            role="button"
            tabindex="0"
            :aria-label="color"
            :aria-pressed="selectedColor === color"
            @click="selectedColor = color"
            @keydown.enter.prevent="selectedColor = color"
            @keydown.space.prevent="selectedColor = color"
            class="w-6 h-6 rounded-full cursor-pointer border-2 transition-all"
            :class="[
              selectedColor === color ? 'scale-110 ring-2 ring-blue-500' : 'hover:scale-105',
            ]"
            :style="{ backgroundColor: color }"
          />
        </div>
        <Button
          label="添加新标签"
          @click="createTagEvent"
          class="!text-sm !px-3 !py-1.5 w-full bg-blue-500 hover:bg-blue-600 text-white"
          :disabled="!newTagName || !selectedColor"
        />
      </div>
    </div>

    <!-- 标签选择列表 -->
    <div class="max-h-[50vh] overflow-y-auto border-t">
      <div v-if="filteredTags.length" class="p-4 grid gap-3">
        <div
          v-for="tag in filteredTags"
          :key="tag.id"
          @click="toggleTag(tag)"
          class="flex items-center gap-3 p-2 rounded-lg cursor-pointer transition-colors"
          :class="[
            isTagSelected(tag)
              ? 'bg-blue-50 dark:bg-blue-900/50'
              : 'hover:bg-gray-100 dark:hover:bg-gray-700',
          ]"
        >
          <span
            class="w-4 h-4 rounded-full shadow-inner"
            :style="{ backgroundColor: tag.color ?? undefined }"
          />
          <span class="text-sm">{{ tag.name }}</span>
          <i v-if="isTagSelected(tag)" class="pi pi-check ml-auto text-blue-500" />
        </div>
      </div>
      <div v-else class="p-6 text-center text-gray-400 text-sm">未找到相关标签</div>
    </div>
  </Dialog>
</template>
<script setup lang="ts">
import { computed, onScopeDispose, reactive, ref, useId } from 'vue';
import { MdEditor } from 'md-editor-v3';
import 'md-editor-v3/lib/style.css';
import CodeMirror from 'vue-codemirror6';
import { oneDark } from '@codemirror/theme-one-dark';
import { cpp } from '@codemirror/lang-cpp';
import Button from 'primevue/button';
import vTooltip from 'primevue/tooltip';
import Checkbox from 'primevue/checkbox';
import Dialog from 'primevue/dialog';
import Divider from 'primevue/divider';
import FloatLabel from 'primevue/floatlabel';
import InputNumber from 'primevue/inputnumber';
import InputText from 'primevue/inputtext';
import Panel from 'primevue/panel';
import RadioButton from 'primevue/radiobutton';
import Select from 'primevue/select';
import Textarea from 'primevue/textarea';
import ToggleSwitch from 'primevue/toggleswitch';
import { renderProblemMarkdown } from '@/features/problems/markdown';
import { useProblemEditor } from '@/features/admin/problemEditor';
import type { ProblemWrite } from '@/features/admin/problemApi';
import { colorPalette } from './palette';
import { registerMarkdownPreview } from '@/themes/classic/components/markdownPreview';

const props = defineProps<{ id?: number; type: 'edit' | 'create' }>();
const {
  draft,
  action,
  compile,
  upload,
  addTag,
  availableTags,
  languages,
  diagnostic,
  tags,
  detail,
  canCompile,
  canCreateTag,
  hasChecker,
  canSave,
  isCompiled,
  spjLanguages,
  load,
  changeMode,
  save,
  verifyChecker,
  uploadImages,
  createTag,
} = useProblemEditor(
  computed(() => props.id),
  props.type === 'edit',
);
const { data: detailData, loading: detailLoading, error: detailError } = detail;
const { busy: isSaving } = action;
const { busy: isCompiling } = compile;
const languageOptions = computed(() => languages.data.value ?? []);
const viewError = computed(
  () =>
    detail.error.value ||
    action.error.value ||
    upload.error.value ||
    languages.error.value ||
    availableTags.error.value ||
    addTag.error.value,
);
const id = useId();
const editorIds = {
  description: `${id}-description`,
  input: `${id}-input`,
  output: `${id}-output`,
  hint: `${id}-hint`,
};
const releasePreviews = Object.values(editorIds).map((key) =>
  registerMarkdownPreview(key, renderProblemMarkdown),
);
onScopeDispose(() => releasePreviews.forEach((release) => release()));
type Example = ProblemWrite['examples'][number];
const collapsed = reactive(new Set<Example>());
const sampleKeys = new WeakMap<Example, number>();
let nextSampleKey = 0;

function sampleKey(sample: Example) {
  const existing = sampleKeys.get(sample);
  if (existing !== undefined) return existing;
  const key = nextSampleKey++;
  sampleKeys.set(sample, key);
  return key;
}
const extensions = [oneDark];
const lang = cpp();
const authOptions = [
  { label: '公开', value: 1 },
  { label: '隐藏', value: 2 },
];
const tagDialogVisible = ref(false);
const searchText = ref('');
const newTagName = ref('');
const selectedColor = ref('#3B82F6');
const showCreate = ref(false);
const judgeCodeDialogVisible = ref(false);
const compileErrorDialogVisible = ref(false);

const filteredTags = computed(() =>
  (availableTags.data.value ?? []).filter((tag) =>
    tag.name.toLocaleLowerCase().includes(searchText.value.trim().toLocaleLowerCase()),
  ),
);

function onTagDialogOpen() {
  tagDialogVisible.value = true;
}

function isTagSelected(tag: { id: number }) {
  return draft.value.tag_ids.includes(tag.id);
}

function removeProblemTag(id: number) {
  draft.value.tag_ids = draft.value.tag_ids.filter((tagId) => tagId !== id);
}

function toggleTag(tag: { id: number }) {
  if (isTagSelected(tag)) removeProblemTag(tag.id);
  else draft.value.tag_ids.push(tag.id);
}

async function createTagEvent() {
  if (await createTag(newTagName.value, selectedColor.value)) {
    newTagName.value = '';
    showCreate.value = false;
  }
}

function addSample() {
  draft.value.examples.push({ input: '', output: '' });
}

function removeSample(index: number) {
  const [sample] = draft.value.examples.splice(index, 1);
  if (sample) collapsed.delete(sample);
}

function toggleSample(sample: Example) {
  if (collapsed.has(sample)) collapsed.delete(sample);
  else collapsed.add(sample);
}

async function compileJudgeCode() {
  await verifyChecker();
  compileErrorDialogVisible.value = !!diagnostic.value;
}
</script>

<style scoped>
/* The installed Panel wraps the old content block in a grid item. Let it shrink to the panel width. */
:deep(.p-panel-content-wrapper) {
  min-width: 0;
}

::v-deep(svg.md-editor-icon) {
  width: 23px !important;
  height: 23px !important;
}
</style>
