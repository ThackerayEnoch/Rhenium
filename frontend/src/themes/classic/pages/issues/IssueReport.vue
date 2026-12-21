<script setup lang="ts">
import { computed } from 'vue';
import { useRouter } from 'vue-router';
import Button from 'primevue/button';
import Card from 'primevue/card';
import Paginator from 'primevue/paginator';
import ProgressSpinner from 'primevue/progressspinner';
import Select from 'primevue/select';
import Tag from 'primevue/tag';
import ToggleButton from 'primevue/togglebutton';
import ToggleSwitch from 'primevue/toggleswitch';
import { useIssueCatalog } from '@/features/issues/catalog';
import { useFeaturePolicy } from '@/features/policy/queries';
import { authorName, formatDate, priorityOptions, statusOptions } from './presentation';

const router = useRouter();
const feedbackStatus = useFeaturePolicy().state('allow_issue_feedback');
const {
  status,
  showClosed,
  priority,
  tagId,
  mine,
  setMine,
  page,
  pageSize,
  result,
  loading,
  error,
  reload,
  tags,
  tagsFailed,
  loadTags,
} = useIssueCatalog();
const availableLabels = computed(() => [{ id: -1, name: '全部' }, ...tags.value]);
const statuses = [{ value: -1, label: '全部' }, ...statusOptions];
const priorities = [{ value: -1, label: '全部' }, ...priorityOptions];
const totalRecords = computed(() => result.value?.total ?? 0);
const startIndex = computed(() =>
  result.value?.items.length ? (result.value.page - 1) * result.value.page_size + 1 : 0,
);
const endIndex = computed(() =>
  startIndex.value ? startIndex.value + (result.value?.items.length ?? 0) - 1 : 0,
);

function onPageChange(event: { page: number; rows: number }) {
  page.value = event.page + 1;
  pageSize.value = event.rows;
}
</script>

<template>
  <div class="w-full mx-auto p-0">
    <Card>
      <template #title>
        <div class="flex justify-between items-center">
          <span class="text-2xl font-bold">问题反馈</span>
          <div class="flex flex-col items-end gap-1">
            <Button
              label="新建反馈"
              @click="router.push({ name: 'NewIssue' })"
              icon="pi pi-plus"
              class="p-button-sm"
              :disabled="feedbackStatus !== 'open'"
            />
            <small v-if="feedbackStatus !== 'open'" role="alert" class="text-yellow-700">
              {{ feedbackStatus === 'failed' ? '反馈设置暂不可用' : '当前暂不允许新建反馈' }}
            </small>
          </div>
        </div>
      </template>

      <template #content>
        <!-- 侧边栏筛选 -->
        <div class="grid md:grid-cols-12 gap-4">
          <!-- 主内容区域 -->
          <div class="md:col-span-8 space-y-4">
            <!-- 筛选条 -->
            <div class="flex flex-wrap items-center gap-2 text-sm">
              <span class="font-medium">筛选：</span>
              <Button
                label="全部"
                class="p-button-text p-button-sm"
                :class="{ 'font-bold text-primary': status === -1 }"
                @click="status = -1"
              />
              <Button
                v-for="filter in statusOptions"
                :key="filter.value"
                :label="filter.label"
                class="p-button-text p-button-sm"
                :class="{ 'font-bold text-primary': status === filter.value }"
                @click="status = filter.value"
              />
              <div class="flex items-center gap-2">
                <ToggleSwitch v-model="showClosed" input-id="issue-show-closed" />
                <label for="issue-show-closed">显示已关闭</label>
              </div>
            </div>
            <div v-if="loading" class="flex flex-col items-center justify-center">
              <ProgressSpinner
                style="width: 50px; height: 50px"
                strokeWidth="8"
                fill="transparent"
                animationDuration=".5s"
                aria-label="加载反馈"
              />
              <span class="mt-2 text-gray-500">加载数据中...</span>
            </div>
            <!-- Issues列表 -->
            <div v-else-if="error" role="alert">
              {{ error }}
              <Button label="重试" text @click="reload" />
            </div>
            <p v-else-if="result?.items.length === 0">没有符合条件的反馈。</p>
            <div
              v-else
              v-for="issue in result?.items"
              :key="issue.id"
              class="border-b pb-4 hover:bg-gray-50 p-2 rounded transition-colors"
            >
              <div class="flex gap-4">
                <!-- 状态图标 -->
                <div class="pt-1">
                  <i v-if="issue.status !== 4" class="pi pi-check-circle text-green-500"></i>
                  <i v-else class="pi pi-lock text-red-500"></i>
                </div>

                <!-- 主要内容 -->
                <div class="flex-1">
                  <div class="flex items-center gap-2">
                    <router-link
                      :to="`/issues/${issue.id}`"
                      class="text-lg font-semibold hover:text-primary"
                    >
                      {{ issue.title }}
                    </router-link>
                    <Tag
                      v-for="label in issue.tags"
                      :key="label.id"
                      :value="label.name"
                      severity="info"
                      class="text-xs"
                    />
                    <!-- 反馈状态标签 -->
                    <Tag
                      v-if="statusOptions[issue.status]"
                      :value="statusOptions[issue.status]?.label"
                      :severity="statusOptions[issue.status]?.severity"
                      class="text-xs"
                    />
                    <!-- 反馈优先级标签 -->
                    <Tag
                      v-if="issue.priority !== -1"
                      :value="issue.priority == 0 ? '低' : issue.priority == 1 ? '中' : '高'"
                      :severity="
                        issue.priority === 0 ? 'info' : issue.priority === 1 ? 'warning' : 'danger'
                      "
                      class="text-xs"
                    />
                  </div>

                  <div class="mt-1 text-sm text-gray-600">
                    #{{ issue.id }} 由 {{ authorName(issue) }} 提交于
                    {{ formatDate(issue.created_at) }}
                  </div>

                  <!-- 评论等信息 -->
                  <div class="mt-2 flex items-center gap-4 text-sm text-gray-500">
                    <span class="flex items-center gap-1">
                      <i class="pi pi-comment"></i>
                      {{ issue.comment_count }}
                    </span>
                  </div>
                </div>
              </div>
            </div>
          </div>

          <!-- 侧边栏 -->
          <div class="md:col-span-4">
            <Card class="shadow-none border">
              <template #title>筛选</template>
              <template #content>
                <div class="space-y-4">
                  <div>
                    <label for="issue-tag-filter" class="block text-sm font-medium mb-2"
                      >标签</label
                    >
                    <Select
                      inputId="issue-tag-filter"
                      v-model="tagId"
                      :options="availableLabels"
                      optionLabel="name"
                      optionValue="id"
                      class="w-full"
                    />
                    <small v-if="tagsFailed" role="alert">
                      标签加载失败。<Button label="重试" text @click="loadTags" />
                    </small>
                  </div>
                  <div>
                    <label for="issue-status-filter" class="block text-sm font-medium mb-2"
                      >状态</label
                    >
                    <Select
                      inputId="issue-status-filter"
                      v-model="status"
                      :options="statuses"
                      optionLabel="label"
                      optionValue="value"
                      class="w-full"
                    />
                  </div>
                  <div>
                    <label for="issue-priority-filter" class="block text-sm font-medium mb-2"
                      >优先级</label
                    >
                    <Select
                      inputId="issue-priority-filter"
                      v-model="priority"
                      :options="priorities"
                      optionLabel="label"
                      optionValue="value"
                      class="w-full"
                    />
                  </div>
                  <div>
                    <label class="block text-sm font-medium mb-2">范围</label>
                    <div class="flex items-center">
                      <ToggleButton
                        :model-value="mine"
                        onLabel="只看我的"
                        offLabel="查看全部"
                        onIcon="pi pi-user"
                        offIcon="pi pi-users"
                        class="w-full text-sm"
                        @update:model-value="setMine"
                      />
                    </div>
                  </div>
                </div>
              </template>
            </Card>
          </div>
        </div>
        <div class="mt-4 flex justify-between items-center relative">
          <div class="text-sm text-gray-600 absolute left-0">
            共 {{ totalRecords }} 条反馈，当前显示 {{ startIndex }}-{{ endIndex }}
          </div>

          <div class="flex justify-center w-full">
            <Paginator
              :first="(page - 1) * pageSize"
              :rows="pageSize"
              :totalRecords="totalRecords"
              @page="onPageChange"
              currentPageReportTemplate="{currentPage}/{totalPages}"
            />
          </div>
        </div>
      </template>
    </Card>
  </div>
</template>
