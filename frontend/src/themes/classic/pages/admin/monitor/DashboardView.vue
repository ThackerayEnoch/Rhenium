<template>
  <div class="min-h-screen p-6 pt-2 pl-0">
    <div class="grid gap-6 max-w-8xl mx-auto ml-2">
      <!-- 第一行：核心指标 -->
      <div class="grid md:grid-cols-4 gap-6">
        <!-- 判题队列 -->
        <Card class="p-4 shadow-sm">
          <template #header>
            <div class="flex items-center gap-2">
              <i class="pi pi-inbox text-blue-500"></i>
              <h3 class="text-lg font-semibold">判题队列</h3>
            </div>
          </template>
          <template #content>
            <Message v-if="dashboard.overview.error.value" severity="error" :closable="false">
              {{ dashboard.overview.error.value }}
            </Message>
            <div class="space-y-1 text-xs">
              <div class="flex justify-between items-center py-0.5">
                <span class="text-gray-600">本地待判题数</span>
                <Tag
                  severity="warning"
                  :value="summary?.pending_queue_length ?? ''"
                  class="text-xs px-2 py-0.5"
                />
              </div>
              <div class="flex justify-between items-center py-0.5">
                <span class="text-gray-600">滞留提交</span>
                <Tag
                  severity="danger"
                  :value="summary?.stuck_count ?? ''"
                  class="text-xs px-2 py-0.5"
                />
              </div>
              <div class="flex justify-between items-center py-0.5">
                <span class="text-gray-600">远程等待账户任务数</span>
                <Tag severity="info" :value="''" class="text-xs px-2 py-0.5 invisible" />
              </div>
              <div class="flex justify-between items-center py-0.5">
                <span class="text-gray-600">远程待判题数</span>
                <Tag severity="success" :value="''" class="text-xs px-2 py-0.5 invisible" />
              </div>
              <div class="flex justify-between items-center py-0.5">
                <span class="text-gray-600">今日判题总数</span>
                <Tag severity="warning" :value="''" class="text-xs px-2 py-0.5 invisible" />
              </div>
              <div class="flex items-center gap-1 text-xs">
                <i class="pi pi-check text-green-500 text-sm"></i>
                <span class="text-gray-600">判题机在线</span>
                <span class="font-medium"
                  >{{ summary?.online_judgers ?? '' }}/{{ summary?.total_judgers ?? '' }}</span
                >
              </div>
            </div>
          </template>
        </Card>
        <Card class="p-4 shadow-sm bg-white rounded-lg">
          <template #header>
            <div class="flex items-center gap-2 text-gray-600">
              <i class="pi pi-chart-line text-blue-400"></i>
              <h3 class="text-base font-medium">用户概况</h3>
            </div>
          </template>
          <template #content>
            <Message v-if="dashboard.overview.error.value" severity="error" :closable="false">
              {{ dashboard.overview.error.value }}
            </Message>
            <div class="space-y-4">
              <div class="flex justify-between items-center py-2 border-b">
                <div class="flex items-center gap-3">
                  <i class="pi pi-wifi text-green-500"></i>
                  <span class="text-sm">当前在线</span>
                </div>
                <div class="text-xl font-bold">{{ onlineUsers ?? '' }}</div>
              </div>

              <div class="flex justify-between items-center py-2">
                <div class="flex items-center gap-3">
                  <i class="pi pi-database text-blue-500"></i>
                  <span class="text-sm">总用户数</span>
                </div>
                <div class="text-xl font-bold">{{ totalUsers ?? '' }}</div>
              </div>
            </div>
          </template>
        </Card>
        <Card class="p-4 md:col-span-2 shadow-sm">
          <template #header>
            <h3 class="text-lg font-semibold">提交统计</h3>
          </template>
          <template #content>
            <Message v-if="dashboard.overview.error.value" severity="error" :closable="false">
              {{ dashboard.overview.error.value }}
            </Message>
            <div class="flex flex-col md:flex-row gap-4 h-full">
              <!-- 左侧数据区 -->
              <div class="flex flex-1 flex-col justify-between gap-4 md:border-r md:pr-4">
                <div class="space-y-1 text-center">
                  <div class="text-2xl md:text-xl lg:text-3xl font-bold">
                    {{ totalSubmit ?? '' }}
                  </div>
                  <div class="text-xs md:text-sm text-gray-500">今日提交</div>
                </div>
                <div class="space-y-1 text-center">
                  <div
                    v-if="totalSubmit !== undefined && totalSubmit !== 0"
                    class="text-2xl md:text-xl lg:text-3xl font-bold text-green-500"
                  >
                    {{ Math.round((solvedSubmit * 100) / totalSubmit) }}%
                  </div>
                  <div
                    v-else-if="totalSubmit === 0"
                    class="text-2xl md:text-xl lg:text-3xl font-bold text-gray-500"
                  >
                    0%
                  </div>
                  <div v-else class="text-2xl md:text-xl lg:text-3xl font-bold text-gray-500"></div>
                  <div class="text-xs md:text-sm text-gray-500">AC率</div>
                </div>
              </div>

              <!-- 右侧图表区 -->
              <div class="flex-[1.5] h-32 md:h-40">
                <Chart
                  type="pie"
                  :data="langData"
                  :options="{
                    ...chartOptions,
                    plugins: {
                      ...chartOptions.plugins,
                      legend: {
                        position: 'bottom',
                        labels: {
                          boxWidth: 12,
                          padding: 8,
                        },
                      },
                    },
                  }"
                />
              </div>
            </div>
          </template>
        </Card>
      </div>

      <!-- 第二行：用户与提交 -->
      <div class="grid md:grid-cols-4 gap-6">
        <!-- 数据库状态 -->
        <Card class="p-4 shadow-sm md:col-span-2">
          <template #header>
            <div class="flex items-center gap-2">
              <i class="pi pi-database text-orange-500"></i>
              <h3 class="text-lg font-semibold truncate">数据库 ({{ dbNodes.length }} nodes)</h3>
            </div>
          </template>
          <template #content>
            <Message v-if="dashboard.system.error.value" severity="error" :closable="false">
              {{ dashboard.system.error.value }}
            </Message>
            <div class="flex flex-col h-full">
              <!-- 横向布局容器 -->
              <div class="md:flex md:space-x-4 md:flex-1">
                <!-- 左侧统计区块 -->
                <div class="md:w-1/3 md:flex md:flex-col">
                  <div class="grid grid-cols-3 md:grid-cols-1 md:flex-1 gap-2 mb-4">
                    <div class="bg-blue-50 p-3 rounded-lg text-center">
                      <div class="text-xl font-bold text-green-600">{{ healthNodes }}</div>
                      <div class="text-xs text-gray-500 mt-1">健康节点</div>
                    </div>
                    <div class="bg-purple-50 p-3 rounded-lg text-center">
                      <div class="text-xl font-bold">
                        {{ avgDelay ?? '' }}{{ avgDelay == null ? '' : 'ms' }}
                      </div>
                      <div class="text-xs text-gray-500 mt-1">平均延迟</div>
                    </div>
                    <div class="bg-orange-50 p-3 rounded-lg text-center">
                      <div class="text-xl font-bold"></div>
                      <div class="text-xs text-gray-500 mt-1">QPS</div>
                    </div>
                  </div>

                  <!-- 概要信息 -->
                  <div class="space-y-2 mt-auto">
                    <div
                      class="flex items-center justify-between text-sm bg-gray-50 px-3 py-2 rounded"
                    >
                      <span class="text-gray-600">主库负载</span>
                      <div class="flex items-center gap-2">
                        <span></span>
                      </div>
                    </div>
                    <Tag
                      severity="warning"
                      :value="''"
                      class="w-full text-xs justify-center invisible"
                    />
                  </div>
                </div>

                <!-- 右侧表格区块 -->
                <div class="md:w-2/3 overflow-x-auto">
                  <DataTable
                    :value="dbNodes"
                    class="p-datatable-sm text-xs"
                    :scrollable="true"
                    scrollHeight="flex"
                    rowHover
                  >
                    <Column field="name" header="节点" sortable style="min-width: 80px">
                      <template #body="{ data }">
                        <div class="flex items-center gap-1">
                          <i class="pi pi-database text-orange-500"></i>
                          <span class="truncate">{{ data.name }}</span>
                        </div>
                      </template>
                    </Column>
                    <Column header="延迟" style="min-width: 80px">
                      <template #body="{ data }">
                        <span
                          :class="
                            data.latency != null && data.latency > 50
                              ? 'text-red-500'
                              : 'text-gray-700'
                          "
                        >
                          {{ data.latency ?? '' }}{{ data.latency == null ? '' : 'ms' }}
                        </span>
                      </template>
                    </Column>
                    <Column field="connection" header="连接数" sortable style="min-width: 90px" />
                    <Column header="同步">
                      <template #body="{ data }">
                        <i v-if="data.inSync === true" class="pi pi-check text-green-500"></i>
                        <i
                          v-else-if="data.inSync === false"
                          class="pi pi-clock text-yellow-500"
                        ></i>
                      </template>
                    </Column>
                  </DataTable>
                </div>
              </div>
            </div>
          </template>
        </Card>
        <!-- 微服务状态 -->
        <Card class="p-4 md:col-span-2 shadow-sm">
          <template #header>
            <div class="flex items-center gap-2">
              <i class="pi pi-cloud text-green-500"></i>
              <h3 class="text-lg font-semibold">微服务</h3>
            </div>
          </template>
          <template #content>
            <Message v-if="dashboard.system.error.value" severity="error" :closable="false">
              {{ dashboard.system.error.value }}
            </Message>
            <DataTable
              :value="services"
              class="p-datatable-sm"
              scrollable
              scrollHeight="300px"
              :rows="5"
              responsiveLayout="scroll"
            >
              <Column field="name" header="服务" sortable>
                <template #body="{ data }">
                  <div class="flex items-center gap-2">
                    <i :class="data.icon" class="text-xs"></i>
                    <span>{{ data.name }}</span>
                  </div>
                </template>
              </Column>
              <Column header="节点信息">
                <template #body="{ data }">
                  <div class="text-xs space-y-1">
                    <div
                      v-if="data.ip != null || data.port != null"
                      class="flex items-center gap-1"
                    >
                      <i class="pi pi-desktop text-gray-400"></i>
                      <span>{{ data.ip }}:{{ data.port }}</span>
                    </div>
                    <div v-if="data.uptime != null" class="flex items-center gap-1">
                      <i class="pi pi-clock text-gray-400"></i>
                      <span>{{ formatUptime(data.uptime) }}</span>
                    </div>
                  </div>
                </template>
              </Column>
              <Column header="性能指标" class="text-right">
                <template #body="{ data }">
                  <div class="text-xs space-y-1">
                    <div v-if="data.cpu != null">CPU: {{ data.cpu }}%</div>
                    <div v-if="data.mem != null">内存: {{ data.mem }}%</div>
                  </div>
                </template>
              </Column>
              <Column header="状态">
                <template #body="{ data }">
                  <Tag :severity="data.status ? 'success' : 'error'" class="text-xs">
                    <div class="flex items-center gap-1">
                      <i :class="data.status ? 'pi-check-circle' : 'pi-exclamation-triangle'"></i>
                      <span>{{ data.status ? '健康' : '过载' }}</span>
                    </div>
                  </Tag>
                </template>
              </Column>
            </DataTable>
          </template>
        </Card>
      </div>

      <!-- 第三行：日志区域 -->
      <div class="grid lg:grid-cols-3 gap-6">
        <!-- 错误日志（占2/3宽度） -->
        <Card class="p-4 lg:col-span-2 shadow-sm">
          <template #header>
            <div class="flex items-center justify-between">
              <h3 class="text-lg font-semibold">错误日志</h3>
              <span class="text-red-500 text-sm"
                >最近50条错误记录<span v-if="summary">
                  · 未解决 {{ summary.unresolved_error_count }}</span
                ></span
              >
            </div>
          </template>
          <template #content>
            <Message v-if="dashboard.errors.error.value" severity="error" :closable="false">
              {{ dashboard.errors.error.value }}
            </Message>
            <Message v-if="errorDetailError" severity="error" :closable="false">
              {{ errorDetailError }}
            </Message>
            <DataTable
              :value="errorLogs"
              class="p-datatable-sm"
              :rows="5"
              scrollable
              scrollHeight="400px"
            >
              <Column field="time" header="时间" header-class="font-semibold" sortable class="w-28">
                <template #body="{ data }">
                  <span class="text-gray-600 text-xs">{{ formatDate(data.created_at) }}</span>
                </template>
              </Column>
              <Column field="level" header="级别" header-class="font-semibold" class="w-20">
                <template #body="{ data }">
                  <Tag
                    :severity="data.level.toUpperCase() === 'ERROR' ? 'danger' : 'warning'"
                    rounded
                  >
                    {{ data.level }}
                  </Tag>
                </template>
              </Column>
              <Column field="message" header="错误信息" header-class="font-semibold">
                <template #body="{ data }">
                  <div class="flex items-center gap-3">
                    <!-- 左侧：查看按钮（优先通过 API 获取详情） -->
                    <div class="shrink-0">
                      <Button
                        icon="pi pi-search"
                        class="p-button-text p-button-sm"
                        :aria-label="'查看错误 ' + data.id"
                        @click="openErrorDetailByApi(data)"
                      />
                    </div>

                    <!-- 右侧：简略消息，文本可点击显示降级详情（不强制调用 API） -->
                    <div class="flex-1">
                      <button
                        class="text-left w-full font-mono text-sm text-gray-700 truncate hover:underline"
                        :aria-label="'查看错误 ' + data.id"
                        @click.prevent="openErrorDetailByApi(data)"
                      >
                        {{ data.message }}
                      </button>
                    </div>
                  </div>
                </template>
              </Column>
              <Column header-class="w-10">
                <template #body="{ data }">
                  <Button
                    icon="pi pi-ellipsis-h"
                    class="p-button-text p-button-sm"
                    @click.stop="openErrorDetailByApi(data)"
                  />
                </template>
              </Column>
            </DataTable>
          </template>
        </Card>

        <!-- 重要操作日志（占1/3宽度） -->
        <Card class="p-4 shadow-sm">
          <template #header>
            <div class="flex items-center justify-between">
              <h3 class="text-lg font-semibold">关键操作</h3>
              <Tag value="历史记录" severity="info" class="text-xs" />
            </div>
          </template>
          <template #content>
            <Message v-if="dashboard.operations.error.value" severity="error" :closable="false">
              {{ dashboard.operations.error.value }}
            </Message>
            <Timeline
              :value="operationLogs"
              layout="vertical"
              align="left"
              class="p-timeline-vertical h-[460px] overflow-y-auto overflow-x-hidden pl-0 pr-2"
            >
              <template #content="{ item }">
                <div class="pl-1 pr-1">
                  <div class="flex items-start justify-between gap-3">
                    <div class="flex-1 min-w-0">
                      <div class="text-sm font-medium text-gray-900 break-words whitespace-normal">
                        {{ item.title }}
                      </div>
                      <div class="text-xs text-gray-500 mt-1">
                        {{ formatDate(String(item.time)) }}
                      </div>
                    </div>
                    <div class="ml-2 flex-shrink-0">
                      <Tag
                        :value="item.type"
                        :severity="
                          item.type === 'DELETE'
                            ? 'danger'
                            : item.type === 'CREATE'
                              ? 'success'
                              : item.type === 'UPDATE'
                                ? 'info'
                                : 'warning'
                        "
                        class="text-xs"
                      />
                    </div>
                  </div>
                  <Divider class="my-2" />
                </div>
              </template>
            </Timeline>
          </template>
        </Card>
      </div>
      <!-- 错误详情对话框 -->
      <Dialog v-model:visible="showErrorDialog" :modal="true" :style="{ width: '720px' }">
        <template #header>
          <div class="flex items-center justify-between w-full">
            <div class="flex items-center gap-3">
              <Tag
                :severity="selectedError?.level.toUpperCase() === 'ERROR' ? 'danger' : 'warning'"
                >{{ selectedError?.level || '' }}</Tag
              >
              <h3 class="text-lg font-semibold">错误详情</h3>
            </div>
            <div class="flex items-center gap-2">
              <Button
                icon="pi pi-copy"
                class="p-button-text"
                :disabled="!selectedError"
                @click="copyErrorMessage"
              />
              <Button icon="pi pi-times" class="p-button-text" @click="showErrorDialog = false" />
            </div>
          </div>
        </template>
        <div v-if="errorDetailLoading" class="flex items-center justify-center h-48">
          <ProgressSpinner />
        </div>
        <Message v-else-if="errorDetailError" severity="error" :closable="false">
          {{ errorDetailError }}
        </Message>
        <div v-else-if="selectedError" class="space-y-3 text-sm">
          <div class="flex items-center justify-between">
            <div class="text-xs text-gray-500">时间</div>
            <div class="font-medium">{{ formatDate(selectedError.created_at) }}</div>
          </div>
          <div class="flex items-center justify-between">
            <div class="text-xs text-gray-500">级别</div>
            <Tag :severity="selectedError.level.toUpperCase() === 'ERROR' ? 'danger' : 'warning'"
              >{{ selectedError.level }}
            </Tag>
          </div>
          <div>
            <div class="text-xs text-gray-500">异常类</div>
            <div class="font-mono text-sm break-words"></div>
          </div>
          <div>
            <div class="text-xs text-gray-500">请求路径</div>
            <div class="font-mono text-sm break-words"></div>
          </div>
          <div>
            <div class="text-xs text-gray-500">HTTP 方法</div>
            <div class="font-mono text-sm"></div>
          </div>
          <div>
            <div class="text-xs text-gray-500">客户端 IP</div>
            <div class="font-mono text-sm"></div>
          </div>
          <div>
            <div class="text-xs text-gray-500">错误信息</div>
            <pre
              class="bg-gray-50 p-3 rounded text-xs overflow-auto">{{ selectedError.detail || selectedError.message }}<template v-if="errorContext">\n{{ errorContext }}</template></pre>
          </div>
        </div>
        <div v-else class="text-center text-gray-500">暂无详细信息</div>
        <template #footer>
          <div class="flex justify-end">
            <Button
              label="关闭"
              icon="pi pi-times"
              class="p-button-text"
              @click="showErrorDialog = false"
            />
          </div>
        </template>
      </Dialog>
    </div>
  </div>
</template>

<script lang="ts" setup>
import { computed, ref } from 'vue';
import Button from 'primevue/button';
import Card from 'primevue/card';
import Chart from 'primevue/chart';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import Dialog from 'primevue/dialog';
import Divider from 'primevue/divider';
import Message from 'primevue/message';
import ProgressSpinner from 'primevue/progressspinner';
import Tag from 'primevue/tag';
import Timeline from 'primevue/timeline';
import { useToast } from 'primevue/usetoast';
import { useAdminDashboard } from '@/features/admin/monitor';
import type { ErrorDetail } from '@/features/admin/monitorApi';

const dashboard = useAdminDashboard();
const toast = useToast();
const chartOptions = {
  plugins: {
    legend: {
      position: 'right' as const,
      labels: { usePointStyle: true, padding: 16, font: { size: 14 } },
    },
  },
  maintainAspectRatio: false,
  responsive: true,
};
const langData = computed(() => ({
  labels:
    dashboard.overview.data.value?.today_languages.map((language) => language.language_name) ?? [],
  datasets: [
    {
      data:
        dashboard.overview.data.value?.today_languages.map(
          (language) => language.submission_count,
        ) ?? [],
      backgroundColor: ['#3B82F6', '#10B981', '#F59E0B', '#6366F1', '#EF4444'],
      hoverBackgroundColor: ['#2563EB', '#059669', '#D97706', '#4F46E5', '#DC2626'],
    },
  ],
}));
const summary = computed(() => dashboard.overview.data.value?.summary);
const dbNodes = computed(() => {
  const database = dashboard.system.data.value?.postgres;
  return database
    ? [
        {
          name: 'PostgreSQL',
          latency: database.latency_ms,
          connection: database.total_connections,
          inSync: undefined,
        },
      ]
    : [];
});
const healthNodes = computed(() => {
  const postgres = dashboard.system.data.value?.postgres;
  return postgres ? Number(postgres.healthy) : '';
});
const avgDelay = computed(() => dashboard.system.data.value?.postgres.latency_ms);
const services = computed(() => {
  const system = dashboard.system.data.value;
  if (!system) return [];
  return [
    { name: 'PostgreSQL', icon: 'pi pi-database', status: system.postgres.healthy },
    {
      name: 'Redis',
      icon: 'pi pi-database',
      status: system.redis.healthy,
      uptime: system.redis.uptime_secs,
    },
    { name: 'RabbitMQ', icon: 'pi pi-inbox', status: system.rabbitmq.healthy },
    { name: 'Storage', icon: 'pi pi-folder', status: system.storage.healthy },
    ...system.judgers.map((judger) => ({
      name: judger.name_or_host,
      icon: 'pi pi-server',
      status: judger.reachable,
    })),
    {
      name: 'API',
      icon: 'pi pi-sitemap',
      status: true,
      uptime: system.api.uptime_secs,
    },
  ];
});
const errorLogs = computed(() => dashboard.errors.data.value?.items ?? []);
const operationLogs = computed(
  () =>
    dashboard.operations.data.value?.items.map((entry) => ({
      title: entry.summary ?? entry.op_type,
      time: entry.created_at,
      type: entry.op_type,
    })) ?? [],
);
const showErrorDialog = ref(false);
const selectedError = ref<ErrorDetail>();
const errorDetailLoading = ref(false);
const errorDetailError = ref('');
const errorContext = computed(() => {
  const context = selectedError.value?.context;
  return context == null ? '' : JSON.stringify(context, null, 2);
});

const totalSubmit = computed(() => summary.value?.today_submissions);
const solvedSubmit = computed(() => summary.value?.today_accepted);
const onlineUsers = computed(() => summary.value?.online_users);
const totalUsers = computed(() => summary.value?.total_users);

function formatUptime(seconds: number | undefined): string {
  if (seconds === undefined) return '';
  const days = Math.floor(seconds / (24 * 3600));
  const hours = Math.floor((seconds % (24 * 3600)) / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const secs = seconds % 60;
  const parts = [];
  if (days > 0) parts.push(`${days}天`);
  if (hours > 0) parts.push(`${hours}小时`);
  if (minutes > 0) parts.push(`${minutes}分钟`);
  parts.push(`${secs}秒`);
  return parts.join(' ');
}

function formatDate(dateString: string): string {
  const date = new Date(dateString);
  return Number.isNaN(date.getTime()) ? '' : date.toLocaleString('zh-CN', { hour12: false });
}

async function openErrorDetailByApi(item: { id: number }) {
  errorDetailLoading.value = true;
  errorDetailError.value = '';
  try {
    selectedError.value = await dashboard.getError(item.id);
    showErrorDialog.value = true;
  } catch {
    errorDetailError.value = '获取错误详情失败，请重试。';
    showErrorDialog.value = true;
  } finally {
    errorDetailLoading.value = false;
  }
}

async function copyErrorMessage() {
  const text = selectedError.value?.detail ?? selectedError.value?.message ?? '';
  try {
    await navigator.clipboard.writeText(text);
    toast.add({ severity: 'success', summary: '已复制到剪贴板', life: 3000 });
  } catch {
    toast.add({ severity: 'error', summary: '复制失败', life: 3000 });
  }
}
</script>
<style scoped>
/* 自定义表格样式 */
::v-deep(.p-timeline-event-opposite) {
  flex: none;
}

.p-datatable-sm .p-datatable-thead > tr > th {
  padding-left: 0.75rem;
  padding-right: 0.75rem;
  padding-top: 0.5rem;
  padding-bottom: 0.5rem;
  font-size: 0.875rem;
}

.p-datatable-sm .p-datatable-tbody > tr > td {
  padding-left: 0.75rem;
  padding-right: 0.75rem;
  padding-top: 0.5rem;
  padding-bottom: 0.5rem;
  font-size: 0.875rem;
}

/* 时间线样式 */
.p-timeline-vertical .p-timeline-event-marker {
  box-shadow: 0 4px 6px rgba(0, 0, 0, 0.08);
}

.p-timeline-vertical .p-timeline-event-connector {
  background-color: #e5e7eb;
}
</style>
