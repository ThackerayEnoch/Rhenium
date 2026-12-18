<script setup lang="ts">
import { computed } from 'vue';
import Badge from 'primevue/badge';
import Button from 'primevue/button';
import Card from 'primevue/card';
import Checkbox from 'primevue/checkbox';
import Chips from 'primevue/chips';
import DatePicker from 'primevue/datepicker';
import Dialog from 'primevue/dialog';
import RadioButton from 'primevue/radiobutton';
import Select from 'primevue/select';
import Tag from 'primevue/tag';
import Textarea from 'primevue/textarea';
import { splitAddresses, useIpBatch } from '@/features/admin/ip';
import { formatDate } from '../presentation';
import {
  policyOptions,
  accessAreaOptions,
  getIpModeLabel,
  getIpScopeLabel,
  getPolicySeverity,
  getAreaSeverity,
} from './ipPresentation';

const { userInput, config, draft, ready, preview, importing, confirm, success, apply, reset } =
  useIpBatch();
const { data: reviewed, loading } = preview;
const { busy } = importing;
const previewData = computed(
  () =>
    reviewed.value?.items.map((row) => ({
      ...row,
      ipScope: row.ip_scope,
      ipv4Mode: row.ipv4_mode,
      ipv6Mode: row.ipv6_mode,
      expireTime: row.expire_at,
      ipv4Whitelist: splitAddresses(row.whitelist, false),
      ipv6Whitelist: splitAddresses(row.whitelist, true),
    })) ?? [],
);
</script>

<template>
  <div class="container mx-auto p-6 w-full">
    <!-- 页面标题 -->
    <div class="flex items-center gap-3 mb-8">
      <i class="pi pi-upload text-3xl text-indigo-600"></i>
      <div>
        <h1 class="text-3xl font-bold text-gray-800">IP策略批量导入</h1>
        <p class="text-gray-600 mt-1">批量配置用户IP访问策略，支持统一设置或个性化配置</p>
      </div>
    </div>

    <div class="grid grid-cols-1 xl:grid-cols-2 gap-8">
      <!-- 左侧：策略配置区域 -->
      <div class="space-y-6">
        <!-- 用户选择区域 -->
        <Card class="shadow-lg border-0">
          <template #header>
            <div class="bg-gradient-to-r from-blue-500 to-indigo-600 text-white p-4 rounded-t-lg">
              <h2 class="text-xl font-semibold flex items-center gap-2">
                <i class="pi pi-users"></i>
                用户选择
              </h2>
            </div>
          </template>
          <template #content>
            <div class="space-y-4">
              <div>
                <label class="block text-sm font-medium text-gray-700 mb-2">选择导入用户</label>
                <Textarea
                  v-model="userInput"
                  aria-label="选择导入用户"
                  placeholder="请输入用户名，每行一个用户&#10;例如：&#10;202231222024&#10;202231222027"
                  rows="6"
                  class="w-full"
                />
                <small class="text-gray-500 mt-1 block">
                  输入用户名（学号），每行一个，预览时由服务端验证。已识别
                  <span class="font-semibold text-indigo-600">{{
                    reviewed?.valid_count ?? 0
                  }}</span>
                  个有效用户
                </small>
              </div>
            </div>
          </template>
        </Card>

        <!-- IPv4策略配置 -->
        <Card class="shadow-lg border-0">
          <template #header>
            <div class="bg-gradient-to-r from-blue-500 to-cyan-600 text-white p-4 rounded-t-lg">
              <h2 class="text-xl font-semibold flex items-center gap-2">
                <i class="pi pi-desktop"></i>
                IPv4策略配置
              </h2>
            </div>
          </template>
          <template #content>
            <div class="space-y-4">
              <div>
                <label class="block text-sm font-medium text-gray-700 mb-2">IPv4访问策略</label>
                <Select
                  v-model="config.ipv4Mode"
                  :options="policyOptions"
                  optionLabel="label"
                  optionValue="value"
                  class="w-full"
                />
              </div>

              <div v-if="config.ipv4Mode === 'WHITELIST'" class="space-y-4">
                <div>
                  <label class="block text-sm font-medium text-gray-700 mb-2">白名单配置方式</label>
                  <div class="flex gap-4">
                    <div class="flex items-center">
                      <RadioButton
                        v-model="config.ipv4WhitelistMode"
                        inputId="ipv4_unified"
                        value="unified"
                      />
                      <label for="ipv4_unified" class="ml-2">统一白名单</label>
                    </div>
                    <div class="flex items-center">
                      <RadioButton
                        v-model="config.ipv4WhitelistMode"
                        inputId="ipv4_individual"
                        value="individual"
                      />
                      <label for="ipv4_individual" class="ml-2">个性化配置</label>
                    </div>
                  </div>
                </div>

                <!-- 统一白名单 -->
                <div v-if="config.ipv4WhitelistMode === 'unified'">
                  <label class="block text-sm font-medium text-gray-700 mb-2">统一IPv4白名单</label>
                  <Chips
                    v-model="config.ipv4UnifiedWhitelist"
                    placeholder="输入IP地址或CIDR网段，按回车添加"
                    class="w-full"
                  />
                  <small class="text-gray-500 mt-1 block">
                    例如：192.168.1.1, 10.0.0.0/24, 172.16.1.100/32 (单独IP会自动添加/32)
                  </small>
                </div>

                <!-- 个性化配置 -->
                <div v-if="config.ipv4WhitelistMode === 'individual'">
                  <label class="block text-sm font-medium text-gray-700 mb-2"
                    >个性化IPv4白名单配置</label
                  >
                  <Textarea
                    v-model="config.ipv4IndividualInput"
                    placeholder="按用户名顺序，每行填写一个用户的白名单"
                    rows="8"
                    class="w-full"
                  />
                  <small class="text-gray-500 mt-1 block">
                    每行对应一个用户的白名单，多个IP用逗号分隔。行数与用户顺序对应。
                  </small>
                </div>
              </div>
            </div>
          </template>
        </Card>

        <!-- IPv6策略配置 -->
        <Card class="shadow-lg border-0">
          <template #header>
            <div class="bg-gradient-to-r from-green-500 to-emerald-600 text-white p-4 rounded-t-lg">
              <h2 class="text-xl font-semibold flex items-center gap-2">
                <i class="pi pi-globe"></i>
                IPv6策略配置
              </h2>
            </div>
          </template>
          <template #content>
            <div class="space-y-4">
              <div>
                <label class="block text-sm font-medium text-gray-700 mb-2">IPv6访问策略</label>
                <Select
                  v-model="config.ipv6Mode"
                  :options="policyOptions"
                  optionLabel="label"
                  optionValue="value"
                  class="w-full"
                />
              </div>

              <div v-if="config.ipv6Mode === 'WHITELIST'" class="space-y-4">
                <div>
                  <label class="block text-sm font-medium text-gray-700 mb-2">白名单配置方式</label>
                  <div class="flex gap-4">
                    <div class="flex items-center">
                      <RadioButton
                        v-model="config.ipv6WhitelistMode"
                        inputId="ipv6_unified"
                        value="unified"
                      />
                      <label for="ipv6_unified" class="ml-2">统一白名单</label>
                    </div>
                    <div class="flex items-center">
                      <RadioButton
                        v-model="config.ipv6WhitelistMode"
                        inputId="ipv6_individual"
                        value="individual"
                      />
                      <label for="ipv6_individual" class="ml-2">个性化配置</label>
                    </div>
                  </div>
                </div>

                <!-- 统一白名单 -->
                <div v-if="config.ipv6WhitelistMode === 'unified'">
                  <label class="block text-sm font-medium text-gray-700 mb-2">统一IPv6白名单</label>
                  <Chips
                    v-model="config.ipv6UnifiedWhitelist"
                    placeholder="输入IPv6地址或CIDR网段，按回车添加"
                    class="w-full"
                  />
                  <small class="text-gray-500 mt-1 block">
                    例如：2001:db8::1, fe80::/64, ::1/128 (单独IP会自动添加/128)
                  </small>
                </div>

                <!-- 个性化配置 -->
                <div v-if="config.ipv6WhitelistMode === 'individual'">
                  <label class="block text-sm font-medium text-gray-700 mb-2"
                    >个性化IPv6白名单配置</label
                  >
                  <Textarea
                    v-model="config.ipv6IndividualInput"
                    placeholder="按用户名顺序，每行填写一个用户的白名单"
                    rows="8"
                    class="w-full"
                  />
                  <small class="text-gray-500 mt-1 block">
                    每行对应一个用户的白名单，多个IP用逗号分隔。行数与用户顺序对应。
                  </small>
                </div>
              </div>
            </div>
          </template>
        </Card>

        <!-- 全局设置 -->
        <Card class="shadow-lg border-0">
          <template #header>
            <div class="bg-gradient-to-r from-purple-500 to-pink-600 text-white p-4 rounded-t-lg">
              <h2 class="text-xl font-semibold flex items-center gap-2">
                <i class="pi pi-cog"></i>
                全局设置
              </h2>
            </div>
          </template>
          <template #content>
            <div class="space-y-4">
              <div>
                <label class="block text-sm font-medium text-gray-700 mb-2">访问区域限制</label>
                <Select
                  v-model="config.ipScope"
                  :options="accessAreaOptions"
                  optionLabel="label"
                  optionValue="value"
                  class="w-full"
                />
              </div>

              <div>
                <label class="block text-sm font-medium text-gray-700 mb-2">过期时间设置</label>
                <div class="flex items-center gap-3 mb-3">
                  <Checkbox v-model="config.neverExpire" binary />
                  <label class="text-sm">永不过期</label>
                </div>
                <DatePicker
                  v-if="!config.neverExpire"
                  v-model="config.expireTime"
                  showTime
                  hourFormat="24"
                  class="w-full"
                  placeholder="选择过期时间"
                  dateFormat="yy/mm/dd"
                />
              </div>
            </div>
          </template>
        </Card>

        <!-- 操作按钮 -->
        <div class="flex gap-4">
          <Button
            label="预览配置"
            icon="pi pi-eye"
            class="p-button-info flex-1"
            @click="preview.load"
            :disabled="!ready || busy"
            :loading="loading"
          />
          <Button
            label="批量导入"
            icon="pi pi-upload"
            class="p-button-success flex-1"
            :disabled="!reviewed || reviewed.error_count !== 0 || busy"
            @click="confirm = true"
          />
          <Button
            label="重置配置"
            icon="pi pi-refresh"
            class="p-button-secondary"
            @click="reset"
            :disabled="busy"
          />
        </div>
      </div>

      <!-- 右侧：实时预览区域 -->
      <div class="space-y-6">
        <Card class="shadow-lg border-0">
          <template #header>
            <div class="bg-gradient-to-r from-orange-500 to-red-600 text-white p-4 rounded-t-lg">
              <h2 class="text-xl font-semibold flex items-center gap-2">
                <i class="pi pi-eye"></i>
                策略预览
                <Badge :value="previewData.length" class="ml-2" />
              </h2>
            </div>
          </template>
          <template #content>
            <div v-if="previewData.length === 0" class="text-center py-12">
              <i class="pi pi-inbox text-6xl text-gray-300 mb-4"></i>
              <p class="text-gray-500 text-lg">暂无预览数据</p>
              <p class="text-gray-400 text-sm">请先配置用户和策略信息</p>
            </div>

            <div v-else class="space-y-4 max-h-96 overflow-y-auto">
              <div
                v-for="user in previewData"
                :key="user.username"
                class="bg-white border border-gray-200 rounded-lg p-4 hover:shadow-md transition-shadow"
              >
                <!-- 用户信息头部 -->
                <div class="flex items-center justify-between mb-3">
                  <div class="flex items-center gap-2">
                    <i class="pi pi-user text-indigo-600"></i>
                    <span class="font-semibold text-gray-800">{{ user.user_id ?? '' }}</span>
                    <Badge :value="user.username" severity="secondary" class="text-xs" />
                  </div>
                  <div class="flex items-center gap-2 text-sm text-gray-500">
                    <Tag :severity="getAreaSeverity(user.ipScope)" class="text-xs">
                      {{ getIpScopeLabel(user.ipScope) }}
                    </Tag>
                  </div>
                </div>

                <p v-if="user.error" role="alert" class="text-red-500">{{ user.error }}</p>
                <!-- IPv4策略 -->
                <div class="grid grid-cols-2 gap-4 mb-3">
                  <div class="bg-blue-50 p-3 rounded-lg border-l-4 border-blue-400">
                    <div class="flex items-center gap-2 mb-2">
                      <i class="pi pi-desktop text-blue-600 text-sm"></i>
                      <span class="text-sm font-medium text-blue-800">IPv4策略</span>
                    </div>
                    <Tag :severity="getPolicySeverity(user.ipv4Mode)" class="text-xs mb-2">
                      {{ getIpModeLabel(user.ipv4Mode) }}
                    </Tag>
                    <div
                      v-if="user.ipv4Mode === 'WHITELIST' && user.ipv4Whitelist.length > 0"
                      class="text-xs text-gray-600"
                    >
                      <div
                        v-for="ip in user.ipv4Whitelist.slice(0, 3)"
                        :key="ip"
                        class="bg-white px-2 py-1 rounded mb-1 font-mono"
                      >
                        {{ ip }}
                      </div>
                      <div v-if="user.ipv4Whitelist.length > 3" class="text-gray-400">
                        +{{ user.ipv4Whitelist.length - 3 }} 更多...
                      </div>
                    </div>
                  </div>

                  <!-- IPv6策略 -->
                  <div class="bg-green-50 p-3 rounded-lg border-l-4 border-green-400">
                    <div class="flex items-center gap-2 mb-2">
                      <i class="pi pi-globe text-green-600 text-sm"></i>
                      <span class="text-sm font-medium text-green-800">IPv6策略</span>
                    </div>
                    <Tag :severity="getPolicySeverity(user.ipv6Mode)" class="text-xs mb-2">
                      {{ getIpModeLabel(user.ipv6Mode) }}
                    </Tag>
                    <div
                      v-if="user.ipv6Mode === 'WHITELIST' && user.ipv6Whitelist.length > 0"
                      class="text-xs text-gray-600"
                    >
                      <div
                        v-for="ip in user.ipv6Whitelist.slice(0, 3)"
                        :key="ip"
                        class="bg-white px-2 py-1 rounded mb-1 font-mono"
                      >
                        {{ ip }}
                      </div>
                      <div v-if="user.ipv6Whitelist.length > 3" class="text-gray-400">
                        +{{ user.ipv6Whitelist.length - 3 }} 更多...
                      </div>
                    </div>
                  </div>
                </div>

                <!-- 过期时间 -->
                <div class="flex items-center gap-2 text-xs text-gray-500">
                  <i class="pi pi-calendar"></i>
                  <span v-if="user.expireTime"> 过期时间: {{ formatDate(user.expireTime) }} </span>
                  <span v-else>永不过期</span>
                </div>
              </div>
            </div>
          </template>
        </Card>

        <!-- 统计信息 -->
        <Card class="shadow-lg border-0">
          <template #header>
            <div class="bg-gradient-to-r from-teal-500 to-cyan-600 text-white p-4 rounded-t-lg">
              <h2 class="text-xl font-semibold flex items-center gap-2">
                <i class="pi pi-chart-bar"></i>
                导入统计
              </h2>
            </div>
          </template>
          <template #content>
            <div class="grid grid-cols-2 gap-4">
              <div class="text-center p-4 bg-indigo-50 rounded-lg">
                <div class="text-2xl font-bold text-indigo-600">
                  {{ reviewed?.valid_count ?? 0 }}
                </div>
                <div class="text-sm text-gray-600">待导入用户</div>
              </div>
              <div class="text-center p-4 bg-green-50 rounded-lg">
                <div class="text-2xl font-bold text-green-600">{{ previewData.length }}</div>
                <div class="text-sm text-gray-600">已配置策略</div>
              </div>
              <div class="text-center p-4 bg-blue-50 rounded-lg">
                <div class="text-2xl font-bold text-blue-600">
                  {{ previewData.filter((u) => u.ipv4Mode === 'WHITELIST').length }}
                </div>
                <div class="text-sm text-gray-600">IPv4白名单</div>
              </div>
              <div class="text-center p-4 bg-emerald-50 rounded-lg">
                <div class="text-2xl font-bold text-emerald-600">
                  {{ previewData.filter((u) => u.ipv6Mode === 'WHITELIST').length }}
                </div>
                <div class="text-sm text-gray-600">IPv6白名单</div>
              </div>
            </div>
          </template>
        </Card>
      </div>
    </div>

    <p v-if="!ready && draft.items.length" role="status">
      每批 1–500 名用户。请选择有效的过期时间。
    </p>
    <p v-if="preview.error.value || importing.error.value" role="alert">
      {{ preview.error.value || importing.error.value }}
    </p>
    <p v-if="success !== undefined" role="status">已更新 {{ success }} 条 IP 策略。</p>
    <Dialog
      v-model:visible="confirm"
      modal
      header="确认批量导入"
      :closable="!busy"
      :closeOnEscape="!busy"
    >
      <p>写入已预览的 {{ reviewed?.valid_count }} 条策略？</p>
      <p v-if="importing.error.value" role="alert">{{ importing.error.value }}</p>
      <template #footer>
        <Button label="取消" severity="secondary" :disabled="busy" @click="confirm = false" />
        <Button label="确认导入" :loading="busy" @click="apply" />
      </template>
    </Dialog>
  </div>
</template>

<style scoped>
/* 自定义滚动条样式 */
.overflow-y-auto::-webkit-scrollbar {
  width: 6px;
}

.overflow-y-auto::-webkit-scrollbar-track {
  background: #f1f1f1;
  border-radius: 3px;
}

.overflow-y-auto::-webkit-scrollbar-thumb {
  background: #c1c1c1;
  border-radius: 3px;
}

.overflow-y-auto::-webkit-scrollbar-thumb:hover {
  background: #a8a8a8;
}

/* 卡片悬停效果 */
.hover\:shadow-md:hover {
  box-shadow:
    0 4px 6px -1px rgba(0, 0, 0, 0.1),
    0 2px 4px -1px rgba(0, 0, 0, 0.06);
}

/* 渐变背景动画 */
.bg-gradient-to-r {
  background-size: 200% 200%;
  animation: gradient 3s ease infinite;
}

@keyframes gradient {
  0% {
    background-position: 0% 50%;
  }

  50% {
    background-position: 100% 50%;
  }

  100% {
    background-position: 0% 50%;
  }
}
</style>
