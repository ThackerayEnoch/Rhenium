<script setup lang="ts">
import { computed, ref } from 'vue';
import { useRoute } from 'vue-router';
import AutoComplete from 'primevue/autocomplete';
import Button from 'primevue/button';
import Checkbox from 'primevue/checkbox';
import Chips from 'primevue/chips';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import DatePicker from 'primevue/datepicker';
import Dialog from 'primevue/dialog';
import InputText from 'primevue/inputtext';
import Select from 'primevue/select';
import Tag from 'primevue/tag';
import ToggleButton from 'primevue/togglebutton';
import vTooltip from 'primevue/tooltip';
import { splitAddresses, useIpStrategy } from '@/features/admin/ip';
import { formatDate } from '../presentation';
import UserIPImportBatch from './UserIPImportBatch.vue';
import {
  policyOptions,
  accessAreaOptions,
  getIpModeLabel,
  getIpScopeLabel,
  getPolicySeverity,
  getAreaSeverity,
} from './ipPresentation';

const {
  permits,
  searchText,
  userId,
  userChoice,
  selected,
  userSearch,
  strategy,
  action,
  form: editData,
  neverExpire,
  expire,
  editing,
  confirmingToggle,
  validation,
  openUser,
  queryByInput,
  searchUsers,
  edit,
  save,
  toggle,
} = useIpStrategy();
const { loading, error, load: loadData } = strategy;
const { busy, error: actionError } = action;
const route = useRoute();
const batch = computed(
  () => permits('whitelist:manage') && (route.query.mode === 'batch' || !canView.value),
);
const canView = computed(() => permits('whitelist:view'));
const mayWrite = computed(() => permits('whitelist:manage'));
const canSearch = computed(() => permits('user:view:all'));
const suggestions = computed(() => userSearch.data.value?.items ?? []);
const showDetailDialog = ref(false);
const selectedDetail = computed(() => {
  const data = strategy.data.value;
  if (!data?.updated_at) return;
  return {
    username: selected.value?.username ?? String(userId.value),
    nickname: selected.value?.nickname,
    ipv4Mode: data.ipv4_mode,
    ipv6Mode: data.ipv6_mode,
    ipScope: data.ip_scope,
    expireTime: data.expire_at,
    isEnabled: data.is_enabled,
    whitelist: data.whitelist,
  };
});
const tableData = computed(() => (selectedDetail.value ? [selectedDetail.value] : []));
const isExpired = (value: string) => Date.parse(value) <= Date.now();
const getIpv4Count = (row: { whitelist: string[] }) => splitAddresses(row.whitelist, false).length;
const getIpv6Count = (row: { whitelist: string[] }) => splitAddresses(row.whitelist, true).length;
</script>

<template>
  <UserIPImportBatch v-if="batch" />
  <div v-else class="container mx-auto p-4">
    <!-- 搜索区域 -->
    <div class="flex flex-wrap gap-4 mb-6 items-center">
      <div v-if="canView" class="flex gap-2 flex-1 min-w-[200px]">
        <AutoComplete
          v-if="canSearch"
          v-model="userChoice"
          :suggestions="suggestions"
          optionLabel="nickname"
          placeholder="搜索用户名/昵称"
          class="flex-1"
          aria-label="搜索用户"
          @complete="searchUsers($event.query)"
          @item-select="openUser($event.value.id, $event.value)"
        />
        <InputText
          v-else
          v-model="searchText"
          placeholder="输入用户 ID"
          class="flex-1"
          aria-label="用户 ID"
          @keydown.enter.prevent="queryByInput"
        />
        <Button
          icon="pi pi-search"
          aria-label="搜索"
          @click="queryByInput"
          v-tooltip.top="'搜索'"
        />
      </div>
      <Button
        v-if="canView && mayWrite && userId && !strategy.data.value?.updated_at"
        label="新增IP规则"
        icon="pi pi-plus"
        @click="edit"
        :disabled="loading || !!error"
      />
      <Button
        v-if="canView && userId"
        label="刷新"
        icon="pi pi-refresh"
        class="p-button-secondary"
        @click="loadData"
      />
    </div>

    <template v-if="canView">
      <p v-if="error || validation || userSearch.error.value" role="alert">
        {{ error || validation || userSearch.error.value }}
      </p>
      <!-- 数据表格 -->
      <DataTable
        :value="tableData"
        class="p-datatable-sm"
        stripedRows
        paginator
        :rows="10"
        :loading="loading"
        paginatorTemplate="FirstPageLink PrevPageLink PageLinks NextPageLink LastPageLink CurrentPageReport"
        currentPageReportTemplate="显示 {first} 到 {last} 条，共 {totalRecords} 条"
      >
        <template #empty>{{ userId ? '此用户暂无 IP 策略' : '请选择要查询的用户' }}</template>
        <Column field="username" header="学号" sortable></Column>
        <Column field="nickname" header="昵称" sortable></Column>
        <Column header="IPv4策略" class="policy-column">
          <template #body="{ data }">
            <div class="flex items-center gap-2">
              <i class="pi pi-desktop text-blue-500 text-sm"></i>
              <div class="flex flex-col gap-1">
                <Tag :severity="getPolicySeverity(data.ipv4Mode)" class="policy-tag">
                  {{ getIpModeLabel(data.ipv4Mode) }}
                </Tag>
                <span v-if="data.ipv4Mode === 'WHITELIST'" class="text-xs text-gray-500 pl-1">
                  {{ getIpv4Count(data) }} 个IP
                </span>
              </div>
            </div>
          </template>
        </Column>
        <Column header="IPv6策略" class="policy-column">
          <template #body="{ data }">
            <div class="flex items-center gap-2">
              <i class="pi pi-globe text-green-500 text-sm"></i>
              <div class="flex flex-col gap-1">
                <Tag :severity="getPolicySeverity(data.ipv6Mode)" class="policy-tag">
                  {{ getIpModeLabel(data.ipv6Mode) }}
                </Tag>
                <span v-if="data.ipv6Mode === 'WHITELIST'" class="text-xs text-gray-500 pl-1">
                  {{ getIpv6Count(data) }} 个IP
                </span>
              </div>
            </div>
          </template>
        </Column>
        <Column field="ipScope" header="登录区域" sortable>
          <template #body="{ data }">
            <Tag :severity="getAreaSeverity(data.ipScope)" class="!text-xs">
              {{ getIpScopeLabel(data.ipScope) }}
            </Tag>
          </template>
        </Column>
        <Column field="expireTime" header="过期时间" sortable>
          <template #body="{ data }">
            <span v-if="data.expireTime" :class="{ 'text-red-500': isExpired(data.expireTime) }">
              {{ formatDate(data.expireTime) }}
            </span>
            <span v-else class="text-gray-400">
              <!-- 永不过期显示空白 -->
            </span>
          </template>
        </Column>
        <Column field="isEnabled" header="状态" class="w-32">
          <template #body="{ data }">
            <ToggleButton
              :model-value="data.isEnabled"
              :disabled="!mayWrite"
              onLabel="启用"
              offLabel="禁用"
              onIcon="pi pi-check"
              offIcon="pi pi-times"
              class="w-24"
              @change="confirmingToggle = true"
            />
          </template>
        </Column>
        <Column header="操作" class="w-40">
          <template #body="{ data }">
            <div class="flex gap-1">
              <Button
                icon="pi pi-eye"
                class="p-button-text p-button-sm"
                @click="showDetailDialog = true"
                aria-label="查看详情"
                v-tooltip.top="'查看详情'"
              />
              <Button
                icon="pi pi-pencil"
                class="p-button-text p-button-sm"
                v-if="mayWrite"
                @click="edit"
                aria-label="编辑策略"
                v-tooltip.top="'编辑'"
              />
            </div>
          </template>
        </Column>
      </DataTable>
    </template>
    <!-- 编辑弹窗 -->
    <Dialog
      v-model:visible="editing"
      :header="tableData.length ? 'IP规则编辑' : '新增IP规则'"
      :closable="!busy"
      :closeOnEscape="!busy"
      :style="{ width: '600px' }"
      modal
    >
      <div class="grid gap-4 p-4">
        <div class="col-12 bg-blue-50 p-3 rounded-lg border-l-4 border-blue-400">
          <div class="flex items-center gap-2">
            <i class="pi pi-info-circle text-blue-500"></i>
            <span class="text-sm text-blue-700 font-medium">
              配置用户的IP访问策略，支持IPv4和IPv6策略独立设置
            </span>
          </div>
        </div>
        <div class="col-12">
          <label class="block mb-2 font-medium text-gray-700">
            <i class="pi pi-user text-indigo-500 mr-1"></i>
            选择用户
          </label>
          <InputText
            :model-value="selected?.username ?? String(userId ?? '')"
            class="w-full"
            disabled
          />
          <small class="text-gray-500 mt-1 block">编辑模式下不能更改用户</small>
        </div>

        <div class="col-12">
          <label class="block mb-2 font-medium text-gray-700">
            <i class="pi pi-desktop text-blue-500 mr-1"></i>
            IPv4策略
          </label>
          <Select
            v-model="editData.ipv4Mode"
            :options="policyOptions"
            optionLabel="label"
            optionValue="value"
            class="w-full"
          />
        </div>

        <div v-if="editData.ipv4Mode === 'WHITELIST'" class="col-12">
          <label class="block mb-2 font-medium text-gray-700">IPv4白名单 (按回车保存)</label>
          <Chips v-model="editData.ipv4" placeholder="请输入IP地址或CIDR网段" class="w-full" />
          <small class="text-gray-500 mt-1 block">
            例如：192.168.1.1,10.0.0.0/24,172.16.1.100/32,203.0.113.0/28 (单独IP会自动添加/32)
          </small>
        </div>

        <div class="col-12">
          <label class="block mb-2 font-medium text-gray-700">
            <i class="pi pi-globe text-green-500 mr-1"></i>
            IPv6策略
          </label>
          <Select
            v-model="editData.ipv6Mode"
            :options="policyOptions"
            optionLabel="label"
            optionValue="value"
            class="w-full"
          />
        </div>

        <div v-if="editData.ipv6Mode === 'WHITELIST'" class="col-12">
          <label class="block mb-2 font-medium text-gray-700">IPv6白名单 (按回车保存)</label>
          <Chips v-model="editData.ipv6" placeholder="请输入IPv6地址或CIDR网段" class="w-full" />
          <small class="text-gray-500 mt-1 block">
            例如：2001:db8::1,2001:db8:1::/48,fe80::/64,::1/128 (单独IP会自动添加/128)
          </small>
        </div>

        <div class="col-12">
          <label class="block mb-2 font-medium text-gray-700">
            <i class="pi pi-map-marker text-orange-500 mr-1"></i>
            访问区域
          </label>
          <Select
            v-model="editData.ipScope"
            :options="accessAreaOptions"
            optionLabel="label"
            optionValue="value"
            class="w-full"
          />
        </div>

        <div class="col-12">
          <label class="block mb-2 font-medium text-gray-700">
            <i class="pi pi-calendar text-purple-500 mr-1"></i>
            过期时间
          </label>
          <div class="flex flex-col gap-2">
            <div class="flex items-center gap-2">
              <Checkbox v-model="neverExpire" binary />
              <label for="neverExpire" class="text-sm">永不过期</label>
            </div>
            <DatePicker
              v-if="!neverExpire"
              v-model="expire"
              showTime
              hourFormat="24"
              class="w-full"
              placeholder="选择过期时间"
              dateFormat="yy/mm/dd"
            />
          </div>
        </div>

        <p v-if="actionError" role="alert">{{ actionError }}</p>
        <div class="col-12 flex justify-end gap-3 mt-6 pt-4 border-t border-gray-200">
          <Button
            label="取消"
            icon="pi pi-times"
            class="p-button-text p-button-secondary"
            @click="editing = false"
            :disabled="busy"
          />
          <Button
            label="保存"
            icon="pi pi-check"
            class="p-button-success"
            @click="save"
            :loading="busy"
          />
        </div>
      </div>
    </Dialog>

    <!-- 详情弹窗 -->
    <Dialog v-model:visible="showDetailDialog" header="规则详情" :style="{ width: '700px' }" modal>
      <div v-if="selectedDetail" class="space-y-6">
        <!-- 基本信息 -->
        <div class="bg-gray-50 p-4 rounded-lg">
          <h3 class="text-lg font-semibold text-gray-800 mb-4">基本信息</h3>
          <div class="grid grid-cols-2 gap-4">
            <div class="space-y-2">
              <div class="flex justify-between">
                <span class="text-gray-600 font-medium">学号:</span>
                <span class="text-gray-900">{{ selectedDetail.username }}</span>
              </div>
              <div class="flex justify-between">
                <span class="text-gray-600 font-medium">昵称:</span>
                <span class="text-gray-900">{{ selectedDetail.nickname }}</span>
              </div>
              <div class="flex justify-between">
                <span class="text-gray-600 font-medium">过期时间:</span>
                <span
                  v-if="selectedDetail.expireTime"
                  class="text-gray-900"
                  :class="{ 'text-red-500': isExpired(selectedDetail.expireTime) }"
                >
                  {{ formatDate(selectedDetail.expireTime) }}
                </span>
                <span v-else class="text-gray-400"> 永不过期 </span>
              </div>
            </div>
            <div class="space-y-2">
              <div class="flex justify-between">
                <span class="text-gray-600 font-medium">登录区域:</span>
                <Tag :severity="getAreaSeverity(selectedDetail.ipScope)" class="!text-xs">
                  {{ getIpScopeLabel(selectedDetail.ipScope) }}
                </Tag>
              </div>
              <div class="flex justify-between">
                <span class="text-gray-600 font-medium">创建人:</span>
                <Tag severity="info" class="!text-xs">
                  {{ '' }}
                </Tag>
              </div>
              <div class="flex justify-between">
                <span class="text-gray-600 font-medium">状态:</span>
                <Tag :severity="selectedDetail.isEnabled ? 'success' : 'danger'" class="!text-xs">
                  {{ selectedDetail.isEnabled ? '启用' : '禁用' }}
                </Tag>
              </div>
            </div>
          </div>
        </div>

        <!-- IP策略设置 -->
        <div class="grid grid-cols-2 gap-6">
          <!-- IPv4设置 -->
          <div class="bg-blue-50 p-4 rounded-lg border-l-4 border-blue-400">
            <div class="flex items-center gap-2 mb-3">
              <i class="pi pi-desktop text-blue-500"></i>
              <h4 class="font-semibold text-blue-700">IPv4策略设置</h4>
            </div>
            <div class="space-y-3">
              <div class="flex justify-between items-center">
                <span class="text-gray-600 font-medium">策略类型:</span>
                <Tag :severity="getPolicySeverity(selectedDetail.ipv4Mode)" class="policy-tag">
                  {{ getIpModeLabel(selectedDetail.ipv4Mode) }}
                </Tag>
              </div>
              <div v-if="selectedDetail.ipv4Mode === 'WHITELIST'" class="mt-3">
                <span class="text-gray-600 font-medium block mb-2">白名单IP:</span>
                <div class="bg-white p-3 rounded border text-sm">
                  <div
                    v-if="
                      selectedDetail.whitelist &&
                      Array.isArray(selectedDetail.whitelist) &&
                      splitAddresses(selectedDetail.whitelist, false).length > 0
                    "
                    class="space-y-1"
                  >
                    <div
                      v-for="item in splitAddresses(selectedDetail.whitelist, false)"
                      :key="item"
                      class="inline-block bg-gray-100 px-2 py-1 rounded mr-2 mb-1"
                    >
                      {{ item }}
                    </div>
                  </div>
                  <div v-else class="text-gray-400 italic">未设置白名单IP</div>
                </div>
              </div>
            </div>
          </div>

          <!-- IPv6设置 -->
          <div class="bg-green-50 p-4 rounded-lg border-l-4 border-green-400">
            <div class="flex items-center gap-2 mb-3">
              <i class="pi pi-globe text-green-500"></i>
              <h4 class="font-semibold text-green-700">IPv6策略设置</h4>
            </div>
            <div class="space-y-3">
              <div class="flex justify-between items-center">
                <span class="text-gray-600 font-medium">策略类型:</span>
                <Tag :severity="getPolicySeverity(selectedDetail.ipv6Mode)" class="policy-tag">
                  {{ getIpModeLabel(selectedDetail.ipv6Mode) }}
                </Tag>
              </div>
              <div v-if="selectedDetail.ipv6Mode === 'WHITELIST'" class="mt-3">
                <span class="text-gray-600 font-medium block mb-2">白名单IP:</span>
                <div class="bg-white p-3 rounded border text-sm">
                  <div
                    v-if="
                      selectedDetail.whitelist &&
                      Array.isArray(selectedDetail.whitelist) &&
                      splitAddresses(selectedDetail.whitelist, true).length > 0
                    "
                    class="space-y-1"
                  >
                    <div
                      v-for="item in splitAddresses(selectedDetail.whitelist, true)"
                      :key="item"
                      class="inline-block bg-gray-100 px-2 py-1 rounded mr-2 mb-1"
                    >
                      {{ item }}
                    </div>
                  </div>
                  <div v-else class="text-gray-400 italic">未设置白名单IP</div>
                </div>
              </div>
            </div>
          </div>
        </div>

        <!-- 关闭按钮 -->
        <div class="flex justify-end pt-4 border-t border-gray-200">
          <Button
            label="关闭"
            icon="pi pi-times"
            class="p-button-secondary"
            @click="showDetailDialog = false"
          />
        </div>
      </div>
    </Dialog>
  </div>
  <Dialog
    v-model:visible="confirmingToggle"
    modal
    header="确认策略状态"
    :closable="!busy"
    :closeOnEscape="!busy"
  >
    <p>{{ selectedDetail?.isEnabled ? '禁用' : '启用' }}当前用户的登录 IP 策略？</p>
    <p v-if="actionError" role="alert">{{ actionError }}</p>
    <template #footer>
      <Button
        label="取消"
        severity="secondary"
        :disabled="busy"
        @click="confirmingToggle = false"
      />
      <Button label="确认" :loading="busy" @click="toggle" />
    </template>
  </Dialog>
</template>

<style>
/* 详情项样式 */
.detail-item {
  @apply flex items-start gap-2 py-2 border-b border-gray-100 last:border-0;
}

.detail-label {
  @apply w-24 text-gray-500 font-medium flex-shrink-0;
}

.detail-value {
  @apply flex-1 text-gray-800 break-all;
}

/* Tag颜色增强 */
.p-tag-success {
  @apply bg-green-100 text-green-800 border border-green-300;
  font-weight: 500;
}

.p-tag-danger {
  @apply bg-red-100 text-red-800 border border-red-300;
  font-weight: 500;
}

.p-tag-info {
  @apply bg-blue-100 text-blue-800 border border-blue-300;
  font-weight: 500;
}

.p-tag-warning {
  @apply bg-amber-100 text-amber-800 border border-amber-300;
  font-weight: 500;
}

/* IPv4/IPv6 策略列样式 */
.policy-column {
  min-width: 140px;
}

.policy-tag {
  border-radius: 6px;
  font-size: 11px;
  padding: 4px 8px;
  font-weight: 600;
  letter-spacing: 0.025em;
}

/* 自定义DataTable样式 */
.p-datatable .p-datatable-thead > tr > th {
  font-weight: 600;
  color: #374151;
  background-color: #f9fafb;
}

.p-datatable .p-datatable-tbody > tr > td {
  padding: 12px 8px;
}

.p-datatable .p-datatable-tbody > tr:hover {
  background-color: #f8fafc;
}
</style>
