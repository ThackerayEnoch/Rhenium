<script setup lang="ts">
import Button from 'primevue/button';
import Dialog from 'primevue/dialog';
import Tag from 'primevue/tag';
import { splitAddresses, type IpMode, type IpScope } from '@/features/admin/ip';
import { formatDate } from '../presentation';
import {
  getIpModeLabel,
  getIpScopeLabel,
  getPolicySeverity,
  getAreaSeverity,
} from './ipPresentation';

defineProps<{
  selectedDetail?: {
    username: string;
    nickname?: string;
    ipv4Mode: IpMode;
    ipv6Mode: IpMode;
    ipScope: IpScope;
    expireTime?: string | null;
    isEnabled: boolean;
    remark?: string | null;
    whitelist: string[];
  };
}>();
const showDetailDialog = defineModel<boolean>({ required: true });
const isExpired = (value: string) => Date.parse(value) <= Date.now();
const families = [
  { name: 'IPv4', mode: 'ipv4Mode', ipv6: false, icon: 'pi pi-desktop' },
  { name: 'IPv6', mode: 'ipv6Mode', ipv6: true, icon: 'pi pi-globe' },
] as const;
</script>

<template>
  <Dialog
    v-model:visible="showDetailDialog"
    header="规则详情"
    :style="{ width: 'min(42rem, 94vw)' }"
    :draggable="false"
    modal
  >
    <div v-if="selectedDetail" class="grid min-w-0 gap-4 [overflow-wrap:anywhere]">
      <section class="rounded-lg border border-surface-200 p-3 dark:border-surface-700">
        <h3 class="mb-2 font-semibold">基本信息</h3>
        <dl class="grid grid-cols-1 gap-2 sm:grid-cols-2">
          <div>
            <dt class="font-medium">用户</dt>
            <dd>{{ selectedDetail.username }}</dd>
          </div>
          <div>
            <dt class="font-medium">昵称</dt>
            <dd>{{ selectedDetail.nickname || '未填写' }}</dd>
          </div>
          <div>
            <dt class="font-medium">过期时间</dt>
            <dd>
              <time
                v-if="selectedDetail.expireTime"
                :datetime="selectedDetail.expireTime"
                :class="{ 'text-red-500': isExpired(selectedDetail.expireTime) }"
                >{{ formatDate(selectedDetail.expireTime) }}</time
              >
              <span v-else>永不过期</span>
            </dd>
          </div>
          <div>
            <dt class="font-medium">登录区域</dt>
            <dd>
              <Tag
                :severity="getAreaSeverity(selectedDetail.ipScope)"
                :value="getIpScopeLabel(selectedDetail.ipScope)"
              />
            </dd>
          </div>
          <div>
            <dt class="font-medium">状态</dt>
            <dd>
              <Tag
                :severity="selectedDetail.isEnabled ? 'success' : 'secondary'"
                :value="selectedDetail.isEnabled ? '启用' : '禁用'"
              />
            </dd>
          </div>
          <div v-if="selectedDetail.remark">
            <dt class="font-medium">备注</dt>
            <dd>{{ selectedDetail.remark }}</dd>
          </div>
        </dl>
      </section>
      <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <section
          v-for="family in families"
          :key="family.name"
          class="min-w-0 rounded-lg border border-surface-200 p-3 dark:border-surface-700"
        >
          <h3 class="mb-2 flex items-center gap-2 font-semibold">
            <i :class="family.icon" aria-hidden="true" />{{ family.name }} 策略
          </h3>
          <Tag
            :severity="getPolicySeverity(selectedDetail[family.mode])"
            :value="getIpModeLabel(selectedDetail[family.mode])"
          />
          <ul
            v-if="splitAddresses(selectedDetail.whitelist, family.ipv6).length"
            class="mt-2 grid gap-1"
          >
            <li v-for="value in splitAddresses(selectedDetail.whitelist, family.ipv6)" :key="value">
              {{ value }}
            </li>
          </ul>
          <p v-else-if="selectedDetail[family.mode] === 'WHITELIST'" class="mt-2">
            未设置白名单 IP
          </p>
        </section>
      </div>
    </div>
    <template #footer>
      <Button label="关闭" severity="secondary" @click="showDetailDialog = false" />
    </template>
  </Dialog>
</template>
