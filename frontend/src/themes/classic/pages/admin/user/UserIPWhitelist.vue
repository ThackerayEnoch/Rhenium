<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import Dialog from 'primevue/dialog';
import InputGroup from 'primevue/inputgroup';
import InputText from 'primevue/inputtext';
import Select from 'primevue/select';
import Tag from 'primevue/tag';
import ToggleButton from 'primevue/togglebutton';
import { useIpStrategy } from '@/features/admin/ip';
import { useAdminActor } from '@/features/admin/requests';
import type { IpStrategyQuery } from '@/features/admin/api';
import { formatDate } from '../presentation';
import UserIPImportBatch from './UserIPImportBatch.vue';
import UserIpStrategyEditor from './UserIpStrategyEditor.vue';
import UserIpStrategyDetail from './UserIpStrategyDetail.vue';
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
  targetUserId,
  selected,
  userSearch,
  strategy,
  action,
  form: editData,
  neverExpire,
  expire,
  choosing,
  editing,
  viewing,
  pendingAction,
  list,
  page,
  filterList,
  goToPage,
  openCreate,
  openRow,
  clearTarget,
  chooseTarget,
  searchUsers,
  save,
  confirmAction,
} = useIpStrategy(() => listActive.value);

const { busy } = action;
const { data: policy, loading: detailLoading, error: detailError } = strategy;
const suggestions = computed(() => userSearch.data.value?.items ?? []);
const keyword = ref('');
const status = ref<NonNullable<IpStrategyQuery['status']> | 'all'>('all');
const statusLabels = { enabled: '启用', disabled: '禁用', expired: '已过期' };
const statuses = [
  { value: 'all', label: '全部' },
  ...Object.entries(statusLabels).map(([value, label]) => ({ value, label })),
];
const families = [
  { mode: 'ipv4_mode', count: 'ipv4_cidr_count', title: 'IPv4策略', icon: 'pi pi-desktop' },
  { mode: 'ipv6_mode', count: 'ipv6_cidr_count', title: 'IPv6策略', icon: 'pi pi-globe' },
] as const;

const target = computed(() => selected.value?.username ?? String(targetUserId.value ?? ''));
const selectedDetail = computed(() => {
  const data = policy.value;
  if (!data?.updated_at) return;
  return {
    username: target.value,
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

function search() {
  filterList(keyword.value, status.value === 'all' ? undefined : status.value);
}
watch(status, search);
</script>

<template>
  <UserIPImportBatch v-if="batch" />
  <div v-else-if="listActive" class="w-full min-w-0 p-4">
    <form
      class="mb-4 flex min-w-0 flex-wrap items-center gap-2 md:flex-nowrap"
      aria-label="IP 规则工具栏"
      @submit.prevent="search"
    >
      <InputGroup class="w-full shrink-0 sm:w-[19rem] sm:max-w-[19rem]">
        <InputText
          v-model="keyword"
          maxlength="100"
          class="min-w-0"
          placeholder="输入学号或昵称"
          aria-label="IP 规则关键词"
        />
        <Button type="submit" icon="pi pi-search" aria-label="搜索 IP 规则" />
      </InputGroup>
      <Select
        v-model="status"
        :options="statuses"
        optionLabel="label"
        optionValue="value"
        aria-label="策略状态"
        class="w-28 shrink-0"
      />
      <Button
        v-if="mayWrite"
        type="button"
        label="新增IP规则"
        icon="pi pi-plus"
        class="shrink-0"
        @click="openCreate"
      />
      <Button
        type="button"
        label="刷新"
        icon="pi pi-refresh"
        severity="secondary"
        class="shrink-0"
        @click="list.load()"
      />
    </form>
    <Button v-if="list.error.value" label="重试列表" text @click="list.load()" />
    <DataTable
      v-else
      :value="list.data.value?.items ?? []"
      :loading="list.loading.value"
      paginator
      lazy
      size="small"
      stripedRows
      :rows="10"
      :first="(page - 1) * 10"
      :totalRecords="list.data.value?.total ?? 0"
      :pt="{
        tableContainer: {
          class: 'overflow-x-auto',
          tabindex: 0,
          role: 'region',
          'aria-label': 'IP 规则表格',
        },
      }"
      dataKey="user_id"
      @page="goToPage($event.page + 1)"
    >
      <template #empty>
        <span v-if="!list.loading.value">没有已保存的 IP 策略。</span>
      </template>
      <Column field="username" header="学号" class="min-w-24 [overflow-wrap:anywhere]" />
      <Column field="nickname" header="昵称" class="min-w-20 [overflow-wrap:anywhere]" />
      <Column v-for="family in families" :key="family.mode" :header="family.title">
        <template #body="{ data }">
          <div class="flex items-center gap-1.5 whitespace-nowrap">
            <i :class="family.icon" aria-hidden="true" />
            <Tag
              :severity="getPolicySeverity(data[family.mode])"
              :value="getIpModeLabel(data[family.mode])"
            />
            <small v-if="data[family.count] || data[family.mode] === 'WHITELIST'"
              >{{ data[family.count] }} 个 IP</small
            >
          </div>
        </template>
      </Column>
      <Column header="登录区域" class="whitespace-nowrap">
        <template #body="{ data }">
          <Tag :severity="getAreaSeverity(data.ip_scope)" :value="getIpScopeLabel(data.ip_scope)" />
        </template>
      </Column>
      <Column header="过期时间" class="min-w-24">
        <template #body="{ data }">
          <time
            v-if="data.expire_at"
            :datetime="data.expire_at"
            :class="{ 'text-red-500': data.status === 'expired' }"
          >
            {{ formatDate(data.expire_at) }}
          </time>
          <span v-else>永不过期</span>
        </template>
      </Column>
      <Column header="状态">
        <template #body="{ data }">
          <div class="flex items-center gap-1 whitespace-nowrap">
            <ToggleButton
              v-if="mayWrite"
              :modelValue="data.is_enabled"
              :disabled="busy"
              readonly
              onLabel="启用"
              offLabel="禁用"
              size="small"
              :aria-label="'切换策略状态 · ' + data.username"
              @click="openRow(data, 'toggle')"
            />
            <Tag
              v-if="!mayWrite || data.status === 'expired'"
              :severity="
                data.status === 'enabled'
                  ? 'success'
                  : data.status === 'disabled'
                    ? 'secondary'
                    : 'warn'
              "
              :value="statusLabels[data.status as keyof typeof statusLabels]"
            />
          </div>
        </template>
      </Column>
      <Column header="操作">
        <template #body="{ data }">
          <div class="flex gap-1">
            <Button
              icon="pi pi-eye"
              :aria-label="'查看详情 · ' + data.username"
              text
              size="small"
              @click="openRow(data, 'view')"
            />
            <Button
              v-if="mayWrite"
              icon="pi pi-pencil"
              :aria-label="'编辑规则 · ' + data.username"
              text
              size="small"
              :disabled="busy"
              @click="openRow(data, 'edit')"
            />
            <Button
              v-if="mayWrite"
              icon="pi pi-replay"
              :aria-label="'重置为放行 · ' + data.username"
              text
              severity="warn"
              size="small"
              :disabled="busy"
              @click="openRow(data, 'reset')"
            />
          </div>
        </template>
      </Column>
    </DataTable>
    <UserIpStrategyEditor
      v-model:editing="editing"
      v-model:never-expire="neverExpire"
      v-model:expire="expire"
      :edit-data="editData"
      :choosing="choosing"
      :can-search="canSearch"
      :suggestions="suggestions"
      :target="target"
      :ready="!!policy && !detailLoading"
      :target-error="!!detailError"
      :loading="detailLoading"
      :busy="busy"
      @search="searchUsers"
      @choose="chooseTarget"
      @clear-target="clearTarget"
      @save="save"
    />
    <UserIpStrategyDetail v-model="viewing" :selected-detail="selectedDetail" />
  </div>
  <Dialog
    :visible="!!pendingAction"
    modal
    header="确认策略状态"
    :style="{ width: 'min(32rem, 94vw)' }"
    :closable="!busy"
    :closeOnEscape="!busy"
    @update:visible="!$event && (pendingAction = undefined)"
  >
    <p v-if="pendingAction === 'reset'">重置 {{ target }} 的策略为放行并禁用，保留备注和白名单？</p>
    <p v-else>{{ selectedDetail?.isEnabled ? '禁用' : '启用' }} {{ target }} 的登录 IP 策略？</p>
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
