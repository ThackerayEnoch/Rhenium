<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import DatePicker from 'primevue/datepicker';
import Dialog from 'primevue/dialog';
import InputGroup from 'primevue/inputgroup';
import InputGroupAddon from 'primevue/inputgroupaddon';
import InputText from 'primevue/inputtext';
import MultiSelect from 'primevue/multiselect';
import Skeleton from 'primevue/skeleton';
import Tag from 'primevue/tag';
import ToggleSwitch from 'primevue/toggleswitch';
import vTooltip from 'primevue/tooltip';
import { useAdminUsers } from '@/features/admin/users';
import CustomToggleButton from './CustomToggleButton.vue';
import UserCreateDialog from './UserCreateDialog.vue';
import UserResetPasswordDialog from './UserResetPasswordDialog.vue';
import UserListRowDetails from './UserListRowDetails.vue';
import { formatDate } from '../presentation';

const {
  pageSize: pageLimit,
  page,
  content,
  displayedUsers: users,
  total: totalRecords,
  query,
  search: onSearch,
  permits,
  canView,
  canUpdate,
  canAssign,
  selectedUser,
  dialog,
  roles,
  roleOptions,
  roleSelectionComplete,
  selectedRoleIds,
  teacherAssignMode,
  teacherGrantChecked,
  lockedNonTeacherRoles,
  teacherRevokeFallsBackToUser,
  nickname,
  newPassword,
  resetMode,
  setResetMode,
  defaultPassword,
  defaultPasswordLoading,
  defaultPasswordError,
  revealDefaultPassword,
  clearDefaultPassword,
  copyDefaultPassword,
  expireTime,
  form,
  open,
  close,
  save,
  busy,
} = useAdminUsers();
const isloading = query.loading;
const detailId = ref<number>();
const detailUser = computed(() =>
  canView.value && !isloading.value
    ? users.value.find((row) => row.id === detailId.value)
    : undefined,
);
watch(detailUser, (row) => {
  if (!row) detailId.value = undefined;
});

function openDetails(id: number, event: MouseEvent) {
  if (event.currentTarget instanceof HTMLElement) event.currentTarget.focus();
  detailId.value = id;
}

function onPage(event: { page: number }) {
  page.value = event.page + 1;
}
</script>

<template>
  <div
    class="min-w-0 bg-white dark:bg-gray-800 mt-1 ml-2 mr-2 p-2 sm:p-4 rounded-none shadow-md font-sans"
  >
    <div id="functionArea">
      <div class="p-4 space-x-4 flex items-center">
        <h2 class="text-2xl font-bold text-blue-500">用户列表</h2>
      </div>
      <form
        class="flex flex-wrap items-center gap-3 p-2 sm:flex-nowrap sm:p-4"
        @submit.prevent="onSearch"
      >
        <button
          v-if="permits('user:create')"
          type="button"
          @click="open('create')"
          class="shrink-0 bg-blue-500 hover:bg-blue-600 text-white py-2 px-4 rounded shadow-md"
        >
          + 创建
        </button>
        <InputGroup class="w-full shrink-0 sm:w-[19rem] sm:max-w-[19rem]">
          <InputText
            placeholder="输入关键词"
            v-model="content"
            aria-label="用户关键词"
            class="min-w-0"
          />
          <Button type="submit" icon="pi pi-search" aria-label="搜索用户" />
        </InputGroup>
      </form>
    </div>
    <div v-if="canView" id="DataTableArea" class="min-w-0">
      <p v-if="isloading" role="status">正在加载用户…</p>
      <Button
        v-else-if="query.error.value"
        label="重试"
        severity="secondary"
        text
        @click="query.load()"
      />
      <p v-else-if="!users.length" role="status">没有匹配的用户。</p>
      <DataTable
        v-if="isloading || users.length || totalRecords"
        :value="isloading ? Array(pageLimit).fill({}) : users"
        stripedRows
        :paginator="true"
        :rows="pageLimit"
        lazy
        :first="(page - 1) * pageLimit"
        :totalRecords="totalRecords"
        :pt="{
          tableContainer: {
            role: 'region',
            'aria-label': '用户列表表格',
            tabindex: 0,
            class: 'overflow-x-auto',
          },
        }"
        @page="onPage"
      >
        <Column field="id" style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">ID</span>
          </template>
          <template #body="slotProps">
            <Skeleton v-if="isloading" width="80px"></Skeleton>
            <span v-else>{{ slotProps.data.id }}</span>
          </template>
        </Column>
        <Column field="nickname" style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">昵称</span>
          </template>
          <template #body="slotProps">
            <Skeleton v-if="isloading" width="80px"></Skeleton>
            <span v-else class="inline-block max-w-48 break-all">{{
              slotProps.data.nickname
            }}</span>
          </template>
        </Column>
        <Column field="username" style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">用户名</span>
          </template>
          <template #body="slotProps">
            <Skeleton v-if="isloading" width="80px"></Skeleton>
            <span v-else>{{ slotProps.data.username }}</span>
          </template>
        </Column>
        <Column field="last_login_at" style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">最后登录</span>
          </template>
          <template #body="slotProps">
            <Skeleton v-if="isloading" width="80px"></Skeleton>
            <span v-else>{{ formatDate(slotProps.data.last_login_at) || '无成功登录记录' }}</span>
          </template>
        </Column>
        <Column field="created_at" style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">注册时间</span>
          </template>
          <template #body="slotProps">
            <Skeleton v-if="isloading" width="80px"></Skeleton>
            <span v-else>{{ formatDate(slotProps.data.created_at) }}</span>
          </template>
        </Column>
        <Column field="expire_at" style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">过期时间</span>
          </template>
          <template #body="slotProps">
            <Skeleton v-if="isloading" width="80px"></Skeleton>
            <span v-else>{{ formatDate(slotProps.data.expire_at) || '长期有效' }}</span>
          </template>
        </Column>
        <Column field="status" style="text-align: center" class="m-0 p-0">
          <template #header>
            <span class="flex-1 text-center font-bold">状态</span>
          </template>
          <template #body="slotProps">
            <div class="flex space-x-2 justify-center">
              <Skeleton v-if="isloading" width="80px"></Skeleton>
              <CustomToggleButton
                v-else-if="canUpdate(slotProps.data)"
                class="text-sm m-0 p-0"
                :model-value="!slotProps.data.is_disabled"
                trueLabel="启用"
                falseLabel="禁用"
                @change="open('status', slotProps.data)"
              />
              <span v-else>{{ slotProps.data.is_disabled ? '禁用' : '启用' }}</span>
            </div>
          </template>
        </Column>
        <Column style="text-align: center">
          <template #header>
            <span class="flex-1 text-center font-bold">操作</span>
          </template>
          <template #body="slotProps">
            <Skeleton v-if="isloading" width="80px"></Skeleton>
            <div v-else class="flex space-x-2 justify-center">
              <Button
                label="详情"
                :aria-label="`查看 ${slotProps.data.username} 的详情`"
                aria-haspopup="dialog"
                class="h-9 shrink-0"
                @click="openDetails(slotProps.data.id, $event)"
              />
              <button
                aria-label="编辑昵称"
                v-tooltip.top="'编辑昵称'"
                v-if="canUpdate(slotProps.data)"
                @click="open('nickname', slotProps.data)"
                class="bg-blue-500 hover:bg-blue-700 flex items-center justify-center text-white font-bold p-2 w-14 h-9 rounded"
              >
                <i class="fas fa-edit"></i>
              </button>
              <button
                class="ml-2 bg-yellow-500 flex items-center justify-center hover:bg-yellow-700 text-white font-bold p-2 w-14 h-9 rounded"
                aria-label="重设密码"
                v-tooltip.top="'重设密码'"
                v-if="canUpdate(slotProps.data)"
                @click="open('password', slotProps.data)"
              >
                <i class="fas fa-key"></i>
              </button>
              <button
                class="ml-2 bg-red-500 flex items-center justify-center text-white p-2 rounded w-14 h-9 hover:bg-red-700"
                aria-label="编辑过期时间"
                v-tooltip.top="'编辑过期时间'"
                v-if="canUpdate(slotProps.data)"
                @click="open('expire', slotProps.data)"
              >
                <i class="fas fa-calendar-alt"></i>
              </button>
              <button
                class="ml-2 bg-green-500 flex items-center justify-center text-white p-2 rounded w-14 h-9 hover:bg-green-700"
                aria-label="设置用户组"
                v-tooltip.top="'设置用户组'"
                v-if="canAssign(slotProps.data)"
                @click="open('roles', slotProps.data)"
              >
                <i class="fas fa-users-cog"></i>
              </button>
            </div>
          </template>
        </Column>
      </DataTable>
    </div>
  </div>
  <UserListRowDetails :user="detailUser" @close="detailId = undefined" />
  <Dialog
    id="nickname"
    :visible="dialog === 'nickname'"
    @update:visible="!$event && close()"
    header="编辑昵称"
    :modal="true"
    :closable="false"
    :draggable="false"
    :style="{ width: '90vw', maxWidth: '28rem' }"
    :breakpoints="{ '640px': '95vw' }"
    headerClass="font-bold text-xl border-b-2 border-primary-100 pb-2"
    class="rounded-lg shadow-xl"
  >
    <div class="px-6 py-4">
      <InputGroup class="group relative">
        <InputGroupAddon class="!bg-primary-400 !border-primary-100">
          <i class="pi pi-user-edit text-white"></i>
        </InputGroupAddon>
        <InputText
          v-model="nickname"
          placeholder="请输入新昵称"
          class="!border-l-0 focus:!ring-primary-100 focus:!border-primary-100 flex-1"
          autofocus
          autocomplete="off"
        />
      </InputGroup>
      <div class="text-gray-500 text-sm mt-3 ml-1">
        <i class="pi pi-info-circle mr-1"></i>
        支持中文/英文/数字组合
      </div>
    </div>
    <template #footer>
      <div class="flex justify-between w-full px-4 pb-4">
        <Button
          label="取消"
          icon="pi pi-times"
          class="p-button-text text-gray-500 hover:bg-gray-100 px-5"
          @click="close()"
          :disabled="busy"
        />
        <Button
          label="保存修改"
          icon="pi pi-check"
          class="px-5 bg-primary-500 hover:bg-primary-600 border-none"
          :disabled="!nickname.trim() || busy"
          :loading="busy"
          @click="save"
        />
      </div>
    </template>
  </Dialog>
  <UserResetPasswordDialog
    v-model:password="newPassword"
    :visible="dialog === 'password'"
    :mode="resetMode"
    :busy="busy"
    :default-password="defaultPassword"
    :default-password-loading="defaultPasswordLoading"
    :default-password-error="defaultPasswordError"
    @change-mode="setResetMode"
    @reveal-default-password="revealDefaultPassword"
    @hide-default-password="clearDefaultPassword"
    @copy-default-password="copyDefaultPassword"
    @close="close"
    @save="save"
  />
  <Dialog
    :visible="dialog === 'roles'"
    @update:visible="!$event && close()"
    :style="{ width: '480px', maxWidth: '94vw' }"
    :draggable="false"
    header="分配角色"
    :modal="true"
  >
    <div class="space-y-4">
      <div class="flex flex-col gap-1.5">
        <label class="text-sm font-medium text-muted-color">目标用户</label>
        <div
          class="rounded-lg border border-surface-200 bg-surface-50 px-3 py-2 text-sm font-medium text-color dark:border-surface-700 dark:bg-surface-800/60"
        >
          {{ selectedUser?.nickname || selectedUser?.username }}
          <span v-if="selectedUser?.username" class="ml-1.5 text-xs text-muted-color">
            (@{{ selectedUser.username }})
          </span>
        </div>
      </div>

      <template v-if="teacherAssignMode">
        <div class="flex flex-col gap-1.5">
          <label class="text-sm font-medium text-muted-color">保留的原有角色（只读）</label>
          <div class="flex flex-wrap items-center gap-1.5">
            <Tag
              v-for="role in lockedNonTeacherRoles"
              :key="role.code"
              :value="role.name"
              severity="secondary"
              class="!text-xs"
            />
            <span v-if="!lockedNonTeacherRoles.length" class="text-xs text-muted-color">
              当前仅持有教师角色
            </span>
          </div>
        </div>

        <div
          class="flex items-center justify-between gap-3 rounded-xl border border-surface-200 bg-surface-50/70 px-3.5 py-3 dark:border-surface-700 dark:bg-surface-800/40"
        >
          <div class="min-w-0">
            <label for="teacher-role-toggle" class="block text-sm font-medium text-color">
              授予教师角色（Teacher）
            </label>
            <p class="mt-0.5 text-xs text-muted-color">
              教师仅可授予或撤销目标用户的教师角色，其他角色保持不变。
            </p>
          </div>
          <ToggleSwitch
            v-model="teacherGrantChecked"
            input-id="teacher-role-toggle"
            :disabled="!roleSelectionComplete || busy"
            aria-label="授予教师角色"
          />
        </div>

        <p
          v-if="teacherRevokeFallsBackToUser"
          class="rounded-lg border border-amber-200/80 bg-amber-50/70 px-3 py-2 text-xs text-amber-800 dark:border-amber-900 dark:bg-amber-950/40 dark:text-amber-200"
        >
          取消教师角色后，将自动为该用户保留普通用户（User）角色。
        </p>
        <small class="block text-xs text-muted-color">保存角色可能使该用户的会话失效。</small>
      </template>

      <div v-else class="flex flex-col gap-1.5">
        <label class="text-sm font-medium text-muted-color">角色</label>
        <MultiSelect
          v-model="selectedRoleIds"
          :options="roleOptions"
          option-label="name"
          option-value="id"
          placeholder="选择角色"
          class="w-full"
          :loading="roles.loading.value"
          :disabled="!roleSelectionComplete"
          aria-label="角色"
        />
        <small class="text-xs text-muted-color">保存角色可能使该用户的会话失效。</small>
      </div>
    </div>
    <template #footer>
      <div class="flex justify-end gap-2">
        <Button
          label="取消"
          icon="pi pi-times"
          @click="close()"
          :disabled="busy"
          severity="secondary"
          text
        />
        <Button
          label="确定"
          :loading="busy"
          :disabled="!roleSelectionComplete || (!teacherAssignMode && !selectedRoleIds.length)"
          icon="pi pi-check"
          @click="save"
        />
      </div>
    </template>
  </Dialog>
  <UserCreateDialog
    :visible="dialog === 'create'"
    :form="form"
    v-model:expire-time="expireTime"
    :busy="busy"
    @close="close"
    @save="save"
  />
  <Dialog
    id="expiration"
    :visible="dialog === 'expire'"
    @update:visible="!$event && close()"
    header="编辑过期时间"
    :modal="true"
    :closable="false"
    :draggable="false"
    :style="{ width: '90vw', maxWidth: '28rem' }"
    :breakpoints="{ '640px': '95vw' }"
    headerClass="font-bold text-xl border-b-2 border-primary-100 pb-2"
    class="rounded-lg shadow-xl"
  >
    <div class="px-6 py-4">
      <InputGroup class="group relative">
        <InputGroupAddon class="!bg-primary-400 !border-primary-100">
          <i class="pi pi-calendar text-white"></i>
        </InputGroupAddon>
        <DatePicker
          v-model="expireTime"
          placeholder="请选择过期时间"
          class="!border-l-0 focus:!ring-primary-100 focus:!border-primary-100 flex-1"
          dateFormat="yy-mm-dd"
          showIcon
          iconDisplay="input"
          showButtonBar
          fluid
        />
      </InputGroup>
      <div class="text-gray-500 text-sm mt-3 ml-1">
        <i class="pi pi-info-circle mr-1"></i>
        清空日期可取消过期时间
      </div>
    </div>
    <template #footer>
      <div class="flex justify-between w-full px-4 pb-4">
        <Button
          label="取消"
          icon="pi pi-times"
          class="p-button-text text-gray-500 hover:bg-gray-100 px-5"
          @click="close()"
          :disabled="busy"
        />
        <Button
          label="保存修改"
          icon="pi pi-check"
          class="px-5 bg-primary-500 hover:bg-primary-600 border-none"
          :loading="busy"
          @click="save"
        />
      </div>
    </template>
  </Dialog>
  <Dialog
    :visible="dialog === 'status'"
    modal
    header="确认账户状态"
    @update:visible="!$event && close()"
    :closable="!busy"
    :closeOnEscape="!busy"
  >
    <p>
      {{ selectedUser?.is_disabled ? '启用' : '禁用' }}
      {{ selectedUser?.username }}？禁用会撤销其在线会话。
    </p>
    <template #footer>
      <Button label="取消" severity="secondary" :disabled="busy" @click="close" />
      <Button label="确认" :loading="busy" @click="save" />
    </template>
  </Dialog>
</template>
