<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import Dialog from 'primevue/dialog';
import type { AdminUser } from '@/features/admin/api';
import { safeAvatarUrl } from '@/features/portal/api';
import { formatDate } from '../presentation';

const props = defineProps<{ user?: AdminUser }>();
const emit = defineEmits<{ close: [] }>();
const avatar = computed(() => safeAvatarUrl(props.user?.avatar_url));
const avatarFailed = ref(false);
watch([avatar, () => props.user?.id], () => {
  avatarFailed.value = false;
});
const timeZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
</script>

<template>
  <Dialog
    :visible="!!user"
    header="用户详情"
    modal
    :draggable="false"
    :style="{ width: 'min(38rem, 94vw)' }"
    @update:visible="!$event && emit('close')"
  >
    <template v-if="user">
      <dl class="details">
        <dt>ID</dt>
        <dd>{{ user.id }}</dd>
        <dt>用户名</dt>
        <dd>{{ user.username }}</dd>
        <dt>昵称</dt>
        <dd>{{ user.nickname }}</dd>
        <dt>邮箱</dt>
        <dd>{{ user.email || '未填写' }}</dd>
        <dt>学号</dt>
        <dd>{{ user.student_no || '未填写' }}</dd>
        <dt>头像地址</dt>
        <dd>
          <img
            v-if="avatar && !avatarFailed"
            :src="avatar"
            alt="用户头像"
            class="h-12 w-12 rounded-full object-cover"
            @error="avatarFailed = true"
          />
          <span v-else>{{ user.avatar_url ? '头像不可用' : '无头像' }}</span>
          <span v-if="user.avatar_url" class="block">{{ user.avatar_url }}</span>
        </dd>
        <dt>学校</dt>
        <dd>{{ user.profile.school || '未填写' }}</dd>
        <dt>专业</dt>
        <dd>{{ user.profile.major || '未填写' }}</dd>
        <dt>真实姓名</dt>
        <dd>{{ user.profile.real_name || '未填写' }}</dd>
        <dt>签名</dt>
        <dd class="whitespace-pre-wrap">{{ user.profile.signature || '未填写' }}</dd>
        <dt>密码初始化</dt>
        <dd>{{ user.password_initialized ? '已初始化' : '待初始化' }}</dd>
        <dt>账户状态</dt>
        <dd>{{ user.is_disabled ? '禁用' : '启用' }}</dd>
        <dt>过期时间</dt>
        <dd>
          <template v-if="user.expire_at">
            <time :datetime="user.expire_at">{{ formatDate(user.expire_at) }}</time>
            <span class="ml-2">{{
              Date.parse(user.expire_at) <= Date.now() ? '已过期' : '未过期'
            }}</span>
          </template>
          <template v-else>长期有效</template>
        </dd>
        <dt>注册时间</dt>
        <dd><time :datetime="user.created_at">{{ formatDate(user.created_at) }}</time></dd>
        <dt>更新时间</dt>
        <dd><time :datetime="user.updated_at">{{ formatDate(user.updated_at) }}</time></dd>
        <dt>最后成功登录</dt>
        <dd>
          <time v-if="user.last_login_at" :datetime="user.last_login_at">{{
            formatDate(user.last_login_at)
          }}</time>
          <template v-else>无成功登录记录</template>
        </dd>
        <dt>显示时区</dt>
        <dd>{{ timeZone }}</dd>
        <dt>角色</dt>
        <dd>
          <ul v-if="user.roles.length">
            <li v-for="role in user.roles" :key="role.code">{{ role.name }}（{{ role.code }}）</li>
          </ul>
          <template v-else>无角色</template>
        </dd>
      </dl>
    </template>
  </Dialog>
</template>

<style scoped>
.details {
  display: grid;
  grid-template-columns: minmax(0, 7rem) minmax(0, 1fr);
  gap: 0.5rem 0.75rem;
}
.details dt {
  font-weight: 600;
}
.details dd {
  margin: 0;
  overflow-wrap: anywhere;
}
@media (max-width: 375px) {
  .details {
    grid-template-columns: minmax(0, 1fr);
    gap: 0.25rem;
  }
  .details dd {
    margin-bottom: 0.5rem;
  }
}
</style>
