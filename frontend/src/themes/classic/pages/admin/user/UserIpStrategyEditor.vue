<script setup lang="ts">
import { reactive, ref, watch } from 'vue';
import AutoComplete from 'primevue/autocomplete';
import Button from 'primevue/button';
import Checkbox from 'primevue/checkbox';
import DatePicker from 'primevue/datepicker';
import Dialog from 'primevue/dialog';
import InputText from 'primevue/inputtext';
import Select from 'primevue/select';
import type { AdminUser } from '@/features/admin/api';
import { mergeIpEntries, type useIpStrategy } from '@/features/admin/ip';
import { accessAreaOptions, policyOptions } from './ipPresentation';

const props = defineProps<{
  editData: ReturnType<typeof useIpStrategy>['form'];
  choosing: boolean;
  canSearch: boolean;
  suggestions: AdminUser[];
  ready: boolean;
  targetError: boolean;
  loading: boolean;
  target: string;
  busy: boolean;
}>();
const editing = defineModel<boolean>('editing', { required: true });
const neverExpire = defineModel<boolean>('neverExpire', { required: true });
const expire = defineModel<Date | null>('expire', { required: true });
const emit = defineEmits<{
  save: [];
  search: [keyword: string];
  choose: [target: string | AdminUser];
  clearTarget: [];
}>();
const userChoice = ref<AdminUser | string>();
const idInput = ref('');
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
    userChoice.value = undefined;
    idInput.value = '';
  },
  { flush: 'sync' },
);

watch(
  [editing, () => props.target, () => props.ready],
  () => {
    pending.ipv4 = '';
    pending.ipv6 = '';
  },
  { flush: 'sync' },
);

function userLabel(user: AdminUser) {
  return `${user.nickname} · ${user.username}`;
}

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
  if (props.busy || !props.ready) return;
  commit('ipv4');
  commit('ipv6');
  emit('save');
}
</script>

<template>
  <Dialog
    v-model:visible="editing"
    :header="choosing ? '新增IP规则' : 'IP规则编辑'"
    :draggable="false"
    :closable="!busy"
    :closeOnEscape="!busy"
    :style="{ width: 'min(600px, 94vw)' }"
    modal
  >
    <form
      v-if="choosing"
      class="mb-4 grid min-w-0 gap-2"
      @submit.prevent="!canSearch && emit('choose', idInput)"
    >
      <label for="ip-strategy-target">{{ canSearch ? '选择用户' : '用户 ID' }}</label>
      <AutoComplete
        v-if="canSearch"
        v-model="userChoice"
        inputId="ip-strategy-target"
        :suggestions="suggestions"
        :optionLabel="userLabel"
        placeholder="搜索用户名或昵称"
        :disabled="busy"
        fluid
        @complete="emit('search', $event.query)"
        @update:model-value="(!$event || typeof $event === 'string') && emit('clearTarget')"
        @item-select="emit('choose', $event.value)"
      />
      <div v-else class="flex flex-wrap gap-2">
        <InputText
          id="ip-strategy-target"
          v-model="idInput"
          inputmode="numeric"
          class="min-w-0 flex-1"
          :disabled="busy"
          @input="emit('clearTarget')"
        />
        <Button type="submit" label="查询用户" :disabled="busy" />
      </div>
      <p v-if="ready" class="[overflow-wrap:anywhere]">目标用户 {{ target }}</p>
    </form>
    <p v-else class="mb-4 [overflow-wrap:anywhere]">目标用户 {{ target }}</p>
    <p v-if="loading" role="status">正在加载规则…</p>
    <Button
      v-else-if="targetError && choosing"
      label="重试查询"
      text
      @click="emit('choose', canSearch ? (userChoice ?? '') : idInput)"
    />
    <fieldset v-if="ready" :disabled="busy" class="grid min-w-0 gap-4 border-0 p-0">
      <template v-for="family in families" :key="family.key">
        <div class="col-12">
          <span
            :id="'ip-strategy-label-' + family.key"
            class="block mb-2 font-medium text-surface-700 dark:text-surface-200"
          >
            {{ family.label }}策略
          </span>
          <Select
            v-model="editData[family.mode]"
            :ariaLabelledby="'ip-strategy-label-' + family.key"
            :options="policyOptions"
            optionLabel="label"
            optionValue="value"
            class="w-full"
          />
        </div>

        <div v-if="editData[family.mode] === 'WHITELIST'" class="col-12 min-w-0">
          <label
            :for="'ip-whitelist-' + family.key"
            class="block mb-2 font-medium text-surface-700 dark:text-surface-200"
          >
            {{ family.label }}白名单
          </label>
          <ul v-if="editData[family.key].length" class="mb-2 flex flex-wrap gap-2">
            <li
              v-for="entry in editData[family.key]"
              :key="entry"
              class="flex max-w-full items-center gap-1 rounded bg-surface-100 dark:bg-surface-700 px-2 py-1"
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
        <span id="ip-strategy-scope-label" class="block mb-2 font-medium">
          <i class="pi pi-map-marker mr-1"></i>
          访问区域
        </span>
        <Select
          v-model="editData.ipScope"
          ariaLabelledby="ip-strategy-scope-label"
          :options="accessAreaOptions"
          optionLabel="label"
          optionValue="value"
          class="w-full"
        />
      </div>

      <div class="col-12">
        <label class="block mb-2 font-medium text-surface-700 dark:text-surface-200">
          <i class="pi pi-calendar text-purple-500 mr-1"></i>
          过期时间
        </label>
        <div class="flex flex-col gap-2">
          <div class="flex items-center gap-2">
            <Checkbox v-model="neverExpire" inputId="neverExpire" binary />
            <label for="neverExpire" class="text-sm">永不过期</label>
          </div>
          <DatePicker
            v-if="!neverExpire"
            v-model="expire"
            aria-label="选择过期时间"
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
    </fieldset>
    <template #footer>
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
        :disabled="!ready"
      />
    </template>
  </Dialog>
</template>
