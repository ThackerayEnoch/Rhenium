<script setup lang="ts">
import { useApiClient } from '@/api/client';
import { computed, ref, watch } from 'vue';
import { useRouter } from 'vue-router';
import { MdPreview } from 'md-editor-v3';
import Button from 'primevue/button';
import Card from 'primevue/card';
import Select from 'primevue/select';
import { useNotify } from '@/shared/notify';
import { createIssue, type CreateIssue } from '@/features/issues/api';
import { useFeaturePolicy } from '@/features/policy/queries';
import { useSiteName } from '@/features/site/sitePresentation';
import IssueForm from './IssueForm.vue';
import { priorityOptions } from './presentation';

const client = useApiClient();

const router = useRouter();
const notify = useNotify();
const form = ref<InstanceType<typeof IssueForm>>();
const featurePolicy = useFeaturePolicy();
const feedbackStatus = featurePolicy.state('allow_issue_feedback');

function returnToList() {
  void router.push({ name: 'Issues' });
}

async function save(body: CreateIssue) {
  await createIssue(body, client);
  notify.success('问题反馈提交成功');
  return true;
}

const siteName = useSiteName();
const guidanceContent = computed(
  () => `
  ### ${siteName.value} 问题反馈指南

1. 请清晰描述问题现象
2. 提供您尝试过的操作步骤（如果有）
3. 提供题目编号和提交记录（如果有）
4. 请注明浏览器版本及操作系统
5. 如果可能，提供截图或错误信息

**示例模板**：
\`\`\`markdown
## 问题描述
（简要概述问题）
    加入比赛输入密码后提示加入成功，但无页面跳转，刷新依旧显示无权访问。
    再次输入密码确认后显示用户已加入。
## 题目编号或比赛编号
（如：P1001）
    Contest2134
## 复现步骤
（例如：选择题目后点击提交按钮，页面未响应）
    1.从比赛页面打开Contest2134。
    2.输入密码，点击确认。
    3.提示加入成功，但页面无跳转，刷新后显示无权访问。
## 错误信息
（例如：服务器错误，页面显示“500 Internal Server Error”）
    第一次无错误信息，第二次加入显示用户已加入。
## 附加信息
（设备型号/浏览器版本等）
    Windows11 Firefox 142.0
\`\`\`

  `,
);
watch(
  feedbackStatus,
  (state) => {
    if (state === 'closed') notify.warn('当前暂不允许新建反馈。');
    if (state === 'failed') notify.error('暂时无法读取反馈设置，请重试。');
  },
  { immediate: true },
);
</script>

<template>
  <div class="w-full mx-auto p-4">
    <div class="grid md:grid-cols-12 gap-6">
      <!-- 主表单区域 -->
      <div class="md:col-span-8">
        <Card>
          <template #title>新建问题反馈</template>
          <template #content>
            <div
              v-if="feedbackStatus !== 'open'"
              class="mb-4 p-3 rounded bg-yellow-50 text-yellow-800"
            >
              <Button label="重新读取设置" text size="small" @click="featurePolicy.retry" />
            </div>
            <IssueForm ref="form" :save="save" @cancel="returnToList" @saved="returnToList" />
          </template>
        </Card>
      </div>

      <!-- 右侧辅助信息 -->
      <div class="md:col-span-4">
        <Card class="shadow-none border">
          <template #title>提交指南</template>
          <template #content>
            <div class="prose prose-sm text-gray-600">
              <MdPreview no-katex no-mermaid no-highlight :modelValue="guidanceContent" />
            </div>
          </template>
        </Card>

        <!-- 状态选择 -->
        <Card class="shadow-none border mt-4">
          <template #title>其他选项</template>
          <template #content>
            <div class="space-y-4">
              <div>
                <label for="issue-create-priority" class="block text-sm font-medium mb-2"
                  >优先级</label
                >
                <Select
                  v-if="form"
                  inputId="issue-create-priority"
                  v-model="form.formData.priority"
                  :disabled="form.isSubmitting"
                  :options="priorityOptions"
                  optionLabel="label"
                  optionValue="value"
                  class="w-full"
                />
              </div>
            </div>
          </template>
        </Card>
      </div>
    </div>
  </div>
</template>

<style scoped>
.container {
  max-width: 1280px;
}

/* 调整卡片间距 */
.p-card-content {
  @apply space-y-6;
}
</style>
<style scoped>
/* 自定义滚动条样式 */
:deep(.md-editor-preview-wrapper) {
  max-height: 500px;
  overflow-y: auto;
}
</style>
