<script setup lang="ts">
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
import vTooltip from 'primevue/tooltip';
import { useAdminUsers } from '@/features/admin/users';
import CustomToggleButton from './CustomToggleButton.vue';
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
  canUpdate,
  canAssign,
  selectedUser,
  dialog,
  roles,
  roleOptions,
  roleSelectionComplete,
  selectedRoleIds,
  nickname,
  newPassword,
  expireTime,
  form,
  open,
  close,
  save,
  busy,
  error,
} = useAdminUsers();
const isloading = query.loading;

function onPage(event: { page: number }) {
  page.value = event.page + 1;
}
</script>

<template>
  <div class="bg-white dark:bg-gray-800 mt-1 ml-2 mr-2 p-4 rounded-none shadow-md font-sans">
    <div id="functionArea">
      <!-- 标题 -->
      <div class="p-4 space-x-4 flex items-center">
        <h2 class="text-2xl font-bold text-blue-500">用户列表</h2>
      </div>
      <!-- 操作栏 -->
      <div class="flex items-center space-x-5 p-4">
        <!-- 按钮：创建 -->
        <button
          v-if="permits('user:create')"
          @click="open('create')"
          class="bg-blue-500 hover:bg-blue-600 text-white py-2 px-4 rounded shadow-md"
        >
          + 创建
        </button>
        <!-- 搜索框 -->
        <span class="relative">
          <InputText
            placeholder="输入关键词"
            v-model="content"
            class="p-2 w-64 rounded-md border border-gray-300"
            @keyup.enter="onSearch"
          />
          <i
            class="pi pi-search absolute right-2 top-1/2 transform -translate-y-1/2 text-gray-400"
            @click="onSearch"
          ></i>
        </span>
      </div>
    </div>
    <div id="DataTableArea">
      <p v-if="query.error.value" role="alert">
        {{ query.error.value }} <Button label="重试" text @click="query.load" />
      </p>
      <DataTable
        :value="isloading ? Array(pageLimit).fill({}) : users"
        stripedRows
        :paginator="true"
        :rows="pageLimit"
        lazy
        :first="(page - 1) * pageLimit"
        :totalRecords="totalRecords"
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
            <span v-else>{{ slotProps.data.nickname }}</span>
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
            <span v-else>{{ formatDate(slotProps.data.last_login_at) }}</span>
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
            <span v-else>{{ formatDate(slotProps.data.expire_at) }}</span>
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
    <!-- 主内容区 -->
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

    <!-- 底部操作 -->
    <p v-if="error" role="alert">{{ error }}</p>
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
  <Dialog
    id="password"
    :visible="dialog === 'password'"
    @update:visible="!$event && close()"
    header="重设密码"
    :modal="true"
    :closable="false"
    :style="{ width: '90vw', maxWidth: '28rem' }"
    :breakpoints="{ '640px': '95vw' }"
    :draggable="false"
    headerClass="font-bold text-xl border-b-2 border-primary-100 pb-2"
    class="rounded-lg shadow-xl"
  >
    <!-- 输入框区域 -->
    <div class="px-6 py-4">
      <InputGroup class="flex items-center">
        <InputGroupAddon class="!bg-primary-400 !border-primary-100">
          <i class="pi pi-lock text-white"></i>
        </InputGroupAddon>
        <InputText
          v-model="newPassword"
          placeholder="请输入符合站点要求的新密码"
          type="password"
          class="!border-l-0 focus:!ring-primary-100 focus:!border-primary-100 flex-1"
          autocomplete="new-password"
        />
      </InputGroup>

      <div class="text-gray-500 text-sm mt-3 ml-1">
        <i class="pi pi-info-circle mr-1"></i>建议包含字母、数字和特殊字符
      </div>
    </div>

    <!-- 操作按钮 -->
    <p v-if="error" role="alert">{{ error }}</p>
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
          label="确认修改"
          :loading="busy"
          :disabled="!newPassword"
          icon="pi pi-check"
          class="px-5 bg-primary-500 hover:bg-primary-600 border-none"
          @click="save"
        />
      </div>
    </template>
  </Dialog>
  <Dialog
    :visible="dialog === 'roles'"
    @update:visible="!$event && close()"
    :style="{ width: '450px' }"
    header="分配角色"
    :modal="true"
  >
    <div class="p-fluid">
      <!-- 用户信息行 -->
      <div class="field grid mb-4">
        <label class="col-fixed font-medium text-gray-600" style="width: 80px">用户</label>
        <div class="col">
          <div class="p-inputtext bg-gray-50 border-transparent">
            {{ selectedUser?.nickname }}
          </div>
        </div>
      </div>

      <!-- 角色选择行 -->
      <div class="field grid mb-4">
        <label class="col-fixed font-medium text-gray-600" style="width: 80px">角色</label>
        <div class="col">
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
          <small v-if="roles.error.value">{{ roles.error.value }}</small>
          <small v-else-if="!roles.loading.value && !roleSelectionComplete">
            当前角色集合无法完整读取。
          </small>
          <small>保存角色可能使该用户的会话失效。</small>
        </div>
      </div>
    </div>

    <p v-if="error" role="alert">{{ error }}</p>
    <template #footer>
      <div class="flex justify-end gap-2">
        <Button
          label="取消"
          icon="pi pi-times"
          @click="close()"
          :disabled="busy"
          class="p-button-text text-gray-600 hover:bg-gray-100"
        />
        <Button
          label="确定"
          :loading="busy"
          :disabled="!roleSelectionComplete || !selectedRoleIds.length"
          icon="pi pi-check"
          class="bg-blue-500 hover:bg-blue-600 border-blue-500"
          @click="save"
        />
      </div>
    </template>
  </Dialog>
  <Dialog
    :visible="dialog === 'create'"
    @update:visible="!$event && close()"
    header="新建用户"
    :style="{ width: '520px' }"
    :modal="true"
  >
    <div class="p-fluid space-y-4">
      <!-- 用户名 -->
      <div class="field grid items-center">
        <label class="col-fixed font-medium text-gray-600" style="width: 90px"
          >用户名 <span class="text-red-500">*</span></label
        >
        <div class="col">
          <InputText
            v-model="form.username"
            class="w-full"
            placeholder="输入用户名"
            aria-label="用户名"
          />
        </div>
      </div>

      <!-- 密码 -->
      <div class="field grid items-center">
        <label class="col-fixed font-medium text-gray-600" style="width: 90px"
          >密码 <span class="text-red-500">*</span></label
        >
        <div class="col">
          <InputText
            v-model="form.password"
            type="password"
            autocomplete="new-password"
            class="w-full"
            aria-label="密码"
          />
        </div>
      </div>

      <!-- 昵称 -->
      <div class="field grid items-center">
        <label class="col-fixed font-medium text-gray-600" style="width: 90px">昵称</label>
        <div class="col">
          <InputText v-model="form.nickname" class="w-full" placeholder="输入显示名称" />
        </div>
      </div>

      <!-- 邮箱 -->
      <div class="field grid items-center">
        <label class="col-fixed font-medium text-gray-600" style="width: 90px">邮箱</label>
        <div class="col">
          <InputText
            v-model="form.email"
            class="w-full"
            placeholder="name@example.com"
            type="email"
          />
        </div>
      </div>

      <!-- 专业 -->
      <div class="field grid items-center">
        <label class="col-fixed font-medium text-gray-600" style="width: 90px">专业</label>
        <div class="col">
          <InputText v-model="form.major" class="w-full" placeholder="输入专业全称" />
        </div>
      </div>
      <div class="field grid items-center">
        <label class="col-fixed font-medium text-gray-600" style="width: 90px">过期时间</label>
        <div class="col">
          <DatePicker v-model="expireTime" />
        </div>
      </div>
    </div>

    <p v-if="error" role="alert">{{ error }}</p>
    <template #footer>
      <div class="flex justify-end gap-2">
        <Button
          label="取消"
          @click="close()"
          :disabled="busy"
          class="p-button-text text-gray-500 hover:bg-gray-100"
        />
        <Button
          label="创建用户"
          :loading="busy"
          :disabled="!form.username.trim() || !form.password"
          class="bg-blue-500 hover:bg-blue-600 border-blue-500"
          icon="pi pi-user-plus"
          @click="save"
        />
      </div>
    </template>
  </Dialog>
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
    <!-- 主内容区 -->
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

    <!-- 底部操作 -->
    <p v-if="error" role="alert">{{ error }}</p>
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
    <p v-if="error" role="alert">{{ error }}</p>
    <template #footer>
      <Button label="取消" severity="secondary" :disabled="busy" @click="close" />
      <Button label="确认" :loading="busy" @click="save" />
    </template>
  </Dialog>
</template>
