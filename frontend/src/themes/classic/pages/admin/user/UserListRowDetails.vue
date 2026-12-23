<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import Avatar from 'primevue/avatar';
import Divider from 'primevue/divider';
import Tag from 'primevue/tag';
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
const expiryStatus = computed(() => {
  const expiry = props.user?.expire_at;
  if (!expiry) return '长期有效';
  return Date.parse(expiry) <= Date.now() ? '已过期' : '未过期';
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
      <div class="identity flex items-start gap-3">
        <Avatar
          :image="avatar && !avatarFailed ? avatar : undefined"
          :icon="avatar && !avatarFailed ? undefined : 'pi pi-user'"
          :ariaLabel="
            avatar && !avatarFailed ? '用户头像' : user.avatar_url ? '头像不可用' : '无头像'
          "
          shape="circle"
          size="large"
          :pt="{ image: { width: 48, height: 48, class: 'object-cover' } }"
          class="shrink-0"
          @error="avatarFailed = true"
        />
        <div class="min-w-0">
          <p class="text-lg font-semibold">{{ user.nickname || '未填写' }}</p>
          <p>@{{ user.username }} · ID {{ user.id }}</p>
        </div>
      </div>
      <div class="mt-3 flex flex-wrap gap-2">
        <Tag
          :severity="user.is_disabled ? 'danger' : 'success'"
          :value="user.is_disabled ? '禁用' : '启用'"
        />
        <Tag
          :severity="user.password_initialized ? 'success' : 'warn'"
          :value="user.password_initialized ? '已初始化' : '待初始化'"
        />
        <Tag :severity="expiryStatus === '已过期' ? 'danger' : 'secondary'" :value="expiryStatus" />
      </div>
      <Divider />
      <section class="detail-section">
        <h3>账户与联系</h3>
        <dl class="details">
          <dt>邮箱</dt>
          <dd>{{ user.email || '未填写' }}</dd>
          <dt>学号</dt>
          <dd>{{ user.student_no || '未填写' }}</dd>
          <dt>头像地址</dt>
          <dd>
            <span v-if="!avatar || avatarFailed">{{
              user.avatar_url ? '头像不可用' : '无头像'
            }}</span>
            <span v-if="user.avatar_url" class="block">{{ user.avatar_url }}</span>
          </dd>
        </dl>
      </section>
      <section class="detail-section">
        <h3>学校与个人资料</h3>
        <dl class="details">
          <dt>学校</dt>
          <dd>{{ user.profile.school || '未填写' }}</dd>
          <dt>专业</dt>
          <dd>{{ user.profile.major || '未填写' }}</dd>
          <dt>真实姓名</dt>
          <dd>{{ user.profile.real_name || '未填写' }}</dd>
          <dt>签名</dt>
          <dd class="whitespace-pre-wrap">{{ user.profile.signature || '未填写' }}</dd>
        </dl>
      </section>
      <section class="detail-section">
        <h3>时间与审计</h3>
        <dl class="details">
          <dt>过期时间</dt>
          <dd>
            <template v-if="user.expire_at">
              <time :datetime="user.expire_at">{{ formatDate(user.expire_at) }}</time>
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
        </dl>
      </section>
      <section class="detail-section">
        <h3>角色</h3>
        <ul v-if="user.roles.length" class="flex flex-wrap gap-2">
          <li v-for="role in user.roles" :key="role.code" class="min-w-0 max-w-full">
            <Tag severity="info" class="role-tag">{{ role.name }}（{{ role.code }}）</Tag>
          </li>
        </ul>
        <p v-else>无角色</p>
      </section>
    </template>
  </Dialog>
</template>

<style scoped>
.identity,
.role-tag {
  overflow-wrap: anywhere;
}
.detail-section {
  min-width: 0;
  margin-top: 0.75rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: 0.5rem;
  padding: 0.75rem;
}
.detail-section h3 {
  font-weight: 700;
  margin-bottom: 0.5rem;
}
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
