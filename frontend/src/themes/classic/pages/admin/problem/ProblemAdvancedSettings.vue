<template>
  <div class="mt-6">
    <Button
      type="button"
      label="高级设置"
      severity="secondary"
      :icon="expanded ? 'pi pi-chevron-down' : 'pi pi-chevron-right'"
      :aria-expanded="expanded"
      :aria-controls="settingsId"
      @click="expanded = !expanded"
    />
    <div v-show="expanded" :id="settingsId" class="mt-4">
      <div class="flex flex-wrap items-start gap-4">
        <div>
          <label class="block text-gray-500" for="problem-stack_limit_mb">
            <span class="text-red-500">*</span> 栈限制(MiB)
          </label>
          <InputNumber
            v-model="draft.stack_limit_mb"
            input-id="problem-stack_limit_mb"
            suffix="MiB"
            class="mt-2"
            placeholder="栈限制"
            :invalid="!!stackError"
          />
          <p v-if="stackError" role="alert" class="mt-2 text-red-700 dark:text-red-300">
            {{ stackError }}
          </p>
        </div>
        <div>
          <label for="share" class="block text-gray-500">代码是否可分享</label>
          <ToggleSwitch input-id="share" v-model="draft.code_share" class="mt-2" />
        </div>
      </div>
      <ProblemJudgeSettings
        :editor="editor"
        :save-error="issue?.field === 'checker' ? issue.message : undefined"
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, useId } from 'vue';
import Button from 'primevue/button';
import InputNumber from 'primevue/inputnumber';
import ToggleSwitch from 'primevue/toggleswitch';
import type { ProblemSaveIssue, useProblemEditor } from '@/features/admin/problemEditor';
import ProblemJudgeSettings from './ProblemJudgeSettings.vue';

const { editor, issue } = defineProps<{
  editor: ReturnType<typeof useProblemEditor>;
  issue: ProblemSaveIssue | null;
}>();
const expanded = defineModel<boolean>({ required: true });
const settingsId = useId();
const { draft } = editor;
const stackError = computed(() => (issue?.field === 'stack_limit_mb' ? issue.message : undefined));
</script>
