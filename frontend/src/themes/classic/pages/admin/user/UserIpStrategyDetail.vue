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
</script>

<template>
  <Dialog
    v-model:visible="showDetailDialog"
    header="规则详情"
    :style="{ width: 'min(700px, 94vw)' }"
    modal
  >
    <div v-if="selectedDetail" class="space-y-6">
      <!-- 基本信息 -->
      <div class="bg-gray-50 p-4 rounded-lg">
        <h3 class="text-lg font-semibold text-gray-800 mb-4">基本信息</h3>
        <p v-if="selectedDetail?.remark" class="break-all">备注：{{ selectedDetail.remark }}</p>
        <div class="grid grid-cols-2 gap-4">
          <div class="space-y-2">
            <div class="flex justify-between">
              <span class="text-gray-600 font-medium">用户:</span>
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
            <div
              v-if="
                selectedDetail.ipv4Mode === 'WHITELIST' ||
                splitAddresses(selectedDetail.whitelist, false).length
              "
              class="mt-3"
            >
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
            <div
              v-if="
                selectedDetail.ipv6Mode === 'WHITELIST' ||
                splitAddresses(selectedDetail.whitelist, true).length
              "
              class="mt-3"
            >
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
</template>
