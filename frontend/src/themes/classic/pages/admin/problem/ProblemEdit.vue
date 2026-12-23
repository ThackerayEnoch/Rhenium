<template>
  <div ref="formRoot">
    <Panel>
      <template #header>
        <div class="flex justify-between items-center text-2xl font-bold text-blue-500">
          <span v-if="props.type === 'edit'"> 编辑题目 </span>
          <span v-else>创建题目</span>
        </div>
      </template>
      <Divider />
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
              input-id="problem-time_limit_ms"
              v-model="draft.time_limit_ms"
              suffix="ms"
              class="mt-2 w-full"
              placeholder="时间限制"
            />
          </div>
          <div class="flex-1">
            <label class="text-gray-500"><span class="text-red-500">*</span> 内存限制(MiB)</label>
            <InputNumber
              input-id="problem-memory_limit_mb"
              v-model="draft.memory_limit_mb"
              suffix="MiB"
              class="mt-2 w-full"
              placeholder="内存限制"
            />
          </div>
        </div>
        <div class="w-full mt-6">
          <label class="text-gray-500"><span class="text-red-500">*</span> 题目描述</label>
          <MdEditor
            class="prose max-w-full shadow-md mt-2"
            @on-upload-img="uploadImages"
            :id="editorIds.description"
            :data-problem-field="'description'"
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
            :data-problem-field="'input_desc'"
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
            :data-problem-field="'output_desc'"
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
            :data-problem-field="'hint'"
            :toolbars-exclude="['save']"
            no-mermaid
            no-katex
            no-highlight
            :model-value="draft.hint ?? ''"
            @update:model-value="draft.hint = $event"
          />
        </div>
        <div class="mt-6 max-w-[250px]">
          <label class="text-gray-500"> 可见性</label>
          <Select
            v-model="draft.visibility"
            input-id="problem-visibility"
            :options="authOptions"
            aria-label="可见性"
            optionLabel="label"
            optionValue="value"
            class="mt-2 w-full"
          />
        </div>
        <div id="problem-language_ids" tabindex="-1" class="flex flex-col space-y-2 mt-4">
          <label class="text-gray-500"><span class="text-red-500">*</span> 允许提交语言:</label>
          <div class="flex flex-wrap gap-4">
            <div
              v-for="option in languages.data.value ?? []"
              :key="option.id"
              class="flex items-center mr-2 gap-2"
            >
              <Checkbox
                v-model="draft.language_ids"
                :inputId="option.id.toString()"
                :value="option.id"
              />
              <label v-tooltip.top="option.description" :for="option.id.toString()">{{
                formatLanguageName(option.name)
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
                id="problem-tags"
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
                  <label :for="`problem-sample-input-${index}`" class="block text-sm font-semibold"
                    ><span class="text-red-500">*</span> 样例输入</label
                  >
                  <Textarea
                    :id="`problem-sample-input-${index}`"
                    v-model="sample.input"
                    class="w-full p-2 border rounded"
                    rows="5"
                  />
                </FloatLabel>
              </div>
              <div class="w-1/2">
                <FloatLabel>
                  <label :for="`problem-sample-output-${index}`" class="block text-sm font-semibold"
                    ><span class="text-red-500">*</span> 样例输出</label
                  >
                  <Textarea
                    :id="`problem-sample-output-${index}`"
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
          <Button id="problem-examples" @click="addSample" class="w-full mb-4">添加样例</Button>
        </div>
        <ProblemAdvancedSettings
          v-model="advancedExpanded"
          :editor="editor"
          :issue="advancedIssue"
        />
        <div>
          <Button
            label="保存"
            @click="submit"
            :loading="action.busy.value"
            :disabled="!canAttemptSave"
            icon="pi pi-check"
            class="w-full mt-4"
          />
        </div>
      </template>
    </Panel>
  </div>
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
import { computed, nextTick, onScopeDispose, reactive, ref, useId } from 'vue';
import { MdEditor } from 'md-editor-v3';
import 'md-editor-v3/lib/style.css';
import Button from 'primevue/button';
import vTooltip from 'primevue/tooltip';
import Checkbox from 'primevue/checkbox';
import Dialog from 'primevue/dialog';
import Divider from 'primevue/divider';
import FloatLabel from 'primevue/floatlabel';
import InputNumber from 'primevue/inputnumber';
import InputText from 'primevue/inputtext';
import Panel from 'primevue/panel';
import Select from 'primevue/select';
import Textarea from 'primevue/textarea';
import { renderProblemMarkdown } from '@/features/problems/markdown';
import { formatLanguageName } from '@/features/submissions/languageDisplay';
import { useNotify } from '@/shared/notify';
import { useProblemEditor } from '@/features/admin/problemEditor';
import type { ProblemWrite } from '@/features/admin/problemApi';
import { colorPalette } from './palette';
import ProblemAdvancedSettings from './ProblemAdvancedSettings.vue';
import { registerMarkdownPreview } from '@/themes/classic/components/markdownPreview';

const props = defineProps<{ id?: number; type: 'edit' | 'create' }>();
const editor = useProblemEditor(
  computed(() => props.id),
  props.type === 'edit',
);
const notify = useNotify();
const advancedExpanded = ref(false);
const formRoot = ref<HTMLElement>();
const showValidation = ref(false);
const {
  draft,
  action,
  availableTags,
  languages,
  tags,
  detail,
  canCreateTag,
  canAttemptSave,
  saveIssue,
  load,
  save,
  uploadImages,
  createTag,
} = editor;
const issue = computed(() => (showValidation.value ? saveIssue.value : null));
const advancedIssue = computed(() => (issue.value?.advanced ? issue.value : null));

async function submit() {
  showValidation.value = true;
  const failure = issue.value;
  if (failure) {
    notify.error(failure.message);
    if (failure.advanced) advancedExpanded.value = true;
    const sample = draft.value.examples[failure.exampleIndex ?? -1];
    if (sample) collapsed.delete(sample);
    await nextTick();
    formRoot.value
      ?.querySelector<HTMLElement>(
        `#problem-${failure.field}, [data-problem-field="${failure.field}"] textarea`,
      )
      ?.focus();
    return;
  }
  showValidation.value = false;
  await save();
}
const { data: detailData, loading: detailLoading, error: detailError } = detail;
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
const authOptions = [
  { label: '公开', value: 1 },
  { label: '隐藏', value: 2 },
];
const tagDialogVisible = ref(false);
const searchText = ref('');
const newTagName = ref('');
const selectedColor = ref('#3B82F6');
const showCreate = ref(false);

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
