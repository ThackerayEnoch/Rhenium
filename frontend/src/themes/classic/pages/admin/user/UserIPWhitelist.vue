<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import AutoComplete from 'primevue/autocomplete';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import Dialog from 'primevue/dialog';
import InputText from 'primevue/inputtext';
import Select from 'primevue/select';
import Tag from 'primevue/tag';
import vTooltip from 'primevue/tooltip';
import { useIpStrategy } from '@/features/admin/ip';
import { formatDate } from '../presentation';
import UserIPImportBatch from './UserIPImportBatch.vue';
import UserIpStrategyEditor from './UserIpStrategyEditor.vue';
import UserIpStrategyDetail from './UserIpStrategyDetail.vue';
import { useAdminActor } from '@/features/admin/requests';
import type { IpStrategyQuery } from '@/features/admin/api';
import {
  getIpModeLabel,
  getIpScopeLabel,
  getPolicySeverity,
  getAreaSeverity,
} from './ipPresentation';

const route = useRoute();
const { permits } = useAdminActor();
const canView = computed(() => permits('whitelist:view'));
const mayWrite = computed(() => permits('whitelist:manage'));
const canSearch = computed(() => permits('user:view:all'));
const batch = computed(() => mayWrite.value && (route.query.mode === 'batch' || !canView.value));
const listActive = computed(() => canView.value && !batch.value);
const {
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
  pendingAction,
  validation,
  feedback,
  list,
  page,
  filterList,
  goToPage,
  openUser,
  queryByInput,
  searchUsers,
  edit,
  save,
  confirmAction,
} = useIpStrategy(() => listActive.value);
const { loading, error, load: loadData } = strategy;
const { busy, error: actionError } = action;
const suggestions = computed(() => userSearch.data.value?.items ?? []);
const showDetailDialog = ref(false);
const keyword = ref('');
const status = ref<IpStrategyQuery['status']>();
const statusLabels = { enabled: '启用', disabled: '禁用', expired: '已过期' };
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
    remark: data.remark,
    whitelist: data.whitelist,
  };
});
watch(selectedDetail, (detail) => {
  if (!detail) showDetailDialog.value = false;
});
watch(status, () => filterList(keyword.value, status.value));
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

    <template v-if="listActive">
      <form
        class="mb-3 flex flex-wrap items-end gap-3"
        @submit.prevent="filterList(keyword, status)"
      >
        <label class="grid gap-1"
          >用户名或昵称前缀
          <InputText v-model="keyword" maxlength="100" />
        </label>
        <label class="grid gap-1"
          >策略状态
          <select v-model="status" class="rounded border bg-surface-0 p-2">
            <option :value="undefined">全部</option>
            <option v-for="(label, value) in statusLabels" :key="value" :value="value">
              {{ label }}
            </option>
          </select>
        </label>
        <Button type="submit" label="筛选" />
      </form>
      <p v-if="list.error.value" role="alert">
        {{ list.error.value }} <Button label="重试列表" text @click="list.load()" />
      </p>
      <DataTable
        :value="list.data.value?.items ?? []"
        :loading="list.loading.value"
        paginator
        lazy
        :rows="10"
        :first="(page - 1) * 10"
        :totalRecords="list.data.value?.total ?? 0"
        dataKey="user_id"
        @page="goToPage($event.page + 1)"
      >
        <template #empty>没有已保存的 IP 策略。</template>
        <Column field="user_id" header="用户 ID" />
        <Column field="username" header="用户名" />
        <Column field="nickname" header="昵称" />
        <Column header="IPv4"
          ><template #body="{ data }">
            <Tag :severity="getPolicySeverity(data.ipv4_mode)">{{
              getIpModeLabel(data.ipv4_mode)
            }}</Tag>
            <span v-if="data.ipv4_cidr_count"> {{ data.ipv4_cidr_count }} 个 IP</span>
          </template></Column
        >
        <Column header="IPv6"
          ><template #body="{ data }">
            <Tag :severity="getPolicySeverity(data.ipv6_mode)">{{
              getIpModeLabel(data.ipv6_mode)
            }}</Tag>
            <span v-if="data.ipv6_cidr_count"> {{ data.ipv6_cidr_count }} 个 IP</span>
          </template></Column
        >
        <Column header="访问区域"
          ><template #body="{ data }">
            <Tag :severity="getAreaSeverity(data.ip_scope)">{{
              getIpScopeLabel(data.ip_scope)
            }}</Tag>
          </template></Column
        >
        <Column header="状态"
          ><template #body="{ data }">{{
            statusLabels[data.status as keyof typeof statusLabels]
          }}</template></Column
        >
        <Column field="remark" header="备注" />
        <Column header="过期时间"
          ><template #body="{ data }">{{
            formatDate(data.expire_at) || '永不过期'
          }}</template></Column
        >
        <Column header="更新时间"
          ><template #body="{ data }">{{ formatDate(data.updated_at) }}</template></Column
        >
        <Column header="操作"
          ><template #body="{ data }">
            <Button
              label="选择规则"
              :aria-label="'选择规则 ' + data.username"
              text
              @click="openUser(data.user_id, data)"
            /> </template
        ></Column>
      </DataTable>
      <p v-if="error || validation || userSearch.error.value" role="alert">
        {{ error || validation || userSearch.error.value }}
      </p>
      <p v-if="feedback" role="status">{{ feedback }}</p>
      <section v-if="userId" class="mt-4 border-t pt-3" aria-label="选定的用户规则">
        <h2 class="mb-2 font-semibold">{{ selected?.username ?? userId }} 的登录 IP 策略</h2>
        <p v-if="loading" role="status">正在加载规则…</p>
        <p v-else-if="!error && !selectedDetail">尚未配置 IP 规则。</p>
        <div v-if="selectedDetail" class="flex flex-wrap items-center gap-2">
          <span>{{ selectedDetail.isEnabled ? '启用' : '禁用' }}</span>
          <span
            v-if="
              selectedDetail.isEnabled &&
              selectedDetail.expireTime &&
              Date.parse(selectedDetail.expireTime) <= Date.now()
            "
            >已过期</span
          >
          <Button label="查看详情" text @click="showDetailDialog = true" />
          <Button v-if="mayWrite" label="编辑规则" text @click="edit" />
          <Button
            v-if="mayWrite"
            :label="selectedDetail.isEnabled ? '禁用策略' : '启用策略'"
            text
            @click="pendingAction = 'toggle'"
          />
          <Button
            v-if="mayWrite"
            label="重置为放行"
            severity="warn"
            text
            @click="pendingAction = 'reset'"
          />
        </div>
      </section>
    </template>
    <UserIpStrategyEditor
      v-model:editing="editing"
      v-model:never-expire="neverExpire"
      v-model:expire="expire"
      :edit-data="editData"
      :saved="!!selectedDetail"
      :target="selected?.username ?? String(userId ?? '')"
      :busy="busy"
      :action-error="actionError"
      @save="save"
    />
    <UserIpStrategyDetail v-model="showDetailDialog" :selected-detail="selectedDetail" />
  </div>
  <Dialog
    :visible="!!pendingAction"
    modal
    header="确认策略状态"
    :closable="!busy"
    :closeOnEscape="!busy"
    @update:visible="!$event && (pendingAction = undefined)"
  >
    <p v-if="pendingAction === 'reset'">
      重置 {{ selected?.username ?? userId }} 的策略为放行并禁用，保留备注和白名单？
    </p>
    <p v-else>
      {{ selectedDetail?.isEnabled ? '禁用' : '启用' }} {{ selected?.username ?? userId }} 的登录 IP
      策略？
    </p>
    <p v-if="actionError" role="alert">{{ actionError }}</p>
    <template #footer>
      <Button
        label="取消"
        severity="secondary"
        :disabled="busy"
        @click="pendingAction = undefined"
      />
      <Button label="确认" :loading="busy" @click="confirmAction" />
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
