<script setup lang="ts">
import { reactive, watch } from 'vue';
import Button from 'primevue/button';
import Checkbox from 'primevue/checkbox';
import DatePicker from 'primevue/datepicker';
import Dialog from 'primevue/dialog';
import InputText from 'primevue/inputtext';
import Select from 'primevue/select';
import { mergeIpEntries, type useIpStrategy } from '@/features/admin/ip';
import { accessAreaOptions, policyOptions } from './ipPresentation';

const props = defineProps<{
  editData: ReturnType<typeof useIpStrategy>['form'];
  saved: boolean;
  target: string;
  busy: boolean;
  actionError: string;
}>();
const editing = defineModel<boolean>('editing', { required: true });
const neverExpire = defineModel<boolean>('neverExpire', { required: true });
const expire = defineModel<Date | null>('expire', { required: true });
const emit = defineEmits<{ save: [] }>();
const families = [
  {
    key: 'ipv4',
    mode: 'ipv4Mode',
    label: 'IPv4',
    placeholder: '请输入IP地址或CIDR网段',
    example: '192.0.2.1, 198.51.100.0/24',
  },
  {
    key: 'ipv6',
    mode: 'ipv6Mode',
    label: 'IPv6',
    placeholder: '请输入IPv6地址或CIDR网段',
    example: '2001:db8::1, 2001:db8:1::/48',
  },
] as const;
type Family = (typeof families)[number]['key'];
const pending = reactive({ ipv4: '', ipv6: '' });

watch(
  editing,
  () => {
    pending.ipv4 = '';
    pending.ipv6 = '';
  },
  { flush: 'sync' },
);

function commit(family: Family) {
  if (!editing.value || props.busy || !pending[family]) return;
  props.editData[family] = mergeIpEntries(props.editData[family], pending[family]);
  pending[family] = '';
}

function enter(event: KeyboardEvent, family: Family) {
  if (event.isComposing) return;
  event.preventDefault();
  commit(family);
}

function paste(event: ClipboardEvent, family: Family) {
  const text = event.clipboardData?.getData('text/plain');
  if (!text || !(event.target instanceof HTMLInputElement)) return;
  event.preventDefault();
  const start = event.target.selectionStart ?? pending[family].length;
  const end = event.target.selectionEnd ?? start;
  pending[family] = pending[family].slice(0, start) + text + pending[family].slice(end);
  commit(family);
}

function removeEntry(family: Family, entry: string) {
  props.editData[family] = props.editData[family].filter((value) => value !== entry);
}

function save() {
  if (props.busy) return;
  commit('ipv4');
  commit('ipv6');
  emit('save');
}
</script>

<template>
  <Dialog
    v-model:visible="editing"
    :header="saved ? 'IP规则编辑' : '新增IP规则'"
    :closable="!busy"
    :closeOnEscape="!busy"
    :style="{ width: 'min(600px, 94vw)' }"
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
        <InputText :model-value="target" class="w-full" disabled />
        <small class="text-gray-500 mt-1 block">编辑模式下不能更改用户</small>
      </div>

      <template v-for="family in families" :key="family.key">
        <div class="col-12">
          <label :for="'ip-strategy-' + family.key" class="block mb-2 font-medium text-gray-700">
            {{ family.label }}策略
          </label>
          <Select
            v-model="editData[family.mode]"
            :input-id="'ip-strategy-' + family.key"
            :options="policyOptions"
            optionLabel="label"
            optionValue="value"
            class="w-full"
          />
        </div>

        <div v-if="editData[family.mode] === 'WHITELIST'" class="col-12 min-w-0">
          <label :for="'ip-whitelist-' + family.key" class="block mb-2 font-medium text-gray-700">
            {{ family.label }}白名单
          </label>
          <ul v-if="editData[family.key].length" class="mb-2 flex flex-wrap gap-2">
            <li
              v-for="entry in editData[family.key]"
              :key="entry"
              class="flex max-w-full items-center gap-1 rounded bg-surface-100 px-2 py-1"
            >
              <span class="min-w-0 break-all">{{ entry }}</span>
              <Button
                type="button"
                icon="pi pi-times"
                text
                size="small"
                :aria-label="'移除 ' + entry"
                :disabled="busy"
                @click="removeEntry(family.key, entry)"
              />
            </li>
          </ul>
          <InputText
            :id="'ip-whitelist-' + family.key"
            v-model="pending[family.key]"
            :placeholder="family.placeholder"
            :aria-describedby="'ip-whitelist-help-' + family.key"
            :disabled="busy"
            class="w-full"
            @keydown.enter="enter($event, family.key)"
            @paste="paste($event, family.key)"
            @blur="commit(family.key)"
          />
          <small :id="'ip-whitelist-help-' + family.key" class="text-gray-500 mt-1 block">
            可用逗号、分号或空白分隔，按回车或直接保存。例如：{{ family.example }}
          </small>
        </div>
      </template>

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

      <label class="block">
        备注
        <InputText v-model="editData.remark" class="w-full" />
      </label>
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
</template>
