<script setup lang="ts">
import { useNotify } from '@/shared/notify';
import { ref, watch } from 'vue';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import Dialog from 'primevue/dialog';
import Tag from 'primevue/tag';
import type { useBulkUserResult } from '@/features/admin/bulkUserResult';

const props = defineProps<{
  result: ReturnType<typeof useBulkUserResult>;
  inline?: boolean;
  runActive?: boolean;
}>();
const { accounts, randomAvailable, busy, message, error, dismiss, deliver } = props.result;
const confirming = ref(false);

watch(randomAvailable, (available) => {
  if (!available) confirming.value = false;
});

async function confirmDownload() {
  if (!confirming.value || busy.value) return;
  confirming.value = false;
  await deliver('random');
}

const notify = useNotify();
watch(
  error,
  (value) => {
    if (value) notify.error(value);
  },
  { flush: 'sync' },
);
watch(
  message,
  (value) => {
    if (value) notify.success(value);
  },
  { flush: 'sync' },
);
</script>

<template>
  <section
    v-if="inline && !runActive && accounts?.length"
    class="mt-6 rounded-xl border border-emerald-200 bg-emerald-50/60 p-4 dark:border-emerald-800/70 dark:bg-emerald-950/30"
  >
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="flex flex-wrap items-center gap-2">
        <Tag severity="success" value="已确认创建" />
        <span class="text-sm font-semibold text-surface-900 dark:text-surface-0">
          已成功创建 {{ accounts.length }} 名用户
        </span>
        <span v-if="randomAvailable" class="text-xs text-amber-700 dark:text-amber-300">
          随机初始值仅保留 5 分钟且下载一次后立即清除
        </span>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <Button
          label="复制JSON"
          icon="pi pi-copy"
          severity="info"
          size="small"
          outlined
          :disabled="busy"
          @click="deliver('json')"
        />
        <Button
          label="导出数据"
          icon="pi pi-download"
          severity="secondary"
          size="small"
          outlined
          :disabled="busy"
          @click="deliver('excel')"
        />
        <Button
          v-if="randomAvailable"
          label="下载随机初始值 Excel"
          icon="pi pi-key"
          severity="warn"
          size="small"
          :disabled="busy"
          @click="confirming = true"
        />
        <Button
          label="关闭结果"
          icon="pi pi-times"
          severity="secondary"
          size="small"
          text
          :disabled="busy"
          @click="dismiss"
        />
      </div>
    </div>
    <DataTable
      :value="accounts"
      :paginator="accounts.length > 10"
      :rows="10"
      :rowsPerPageOptions="[10, 20, 50]"
      size="small"
      stripedRows
      class="mt-3 min-w-0"
      :pt="{ tableContainer: { class: 'overflow-auto' } }"
    >
      <Column field="id" header="用户 ID" style="width: 6rem" />
      <Column field="username" header="用户名" class="[overflow-wrap:anywhere]" />
      <Column field="nickname" header="昵称" class="[overflow-wrap:anywhere]" />
      <Column header="首次改密" style="width: 6rem">
        <template #body="{ data }">{{ data.need_change_password ? '需要' : '无需' }}</template>
      </Column>
    </DataTable>
  </section>

  <Dialog
    v-if="inline"
    :visible="confirming && randomAvailable"
    modal
    header="下载已创建账号随机初始值 Excel"
    :style="{ width: 'min(34rem, 94vw)' }"
    @update:visible="!$event && (confirming = false)"
  >
    <p class="text-sm leading-relaxed text-surface-700 dark:text-surface-200">
      下载文件仅包含已确认创建账号的可读取随机初始值。文件保存在应用之外且无法撤回，下载启动后内存中的敏感凭据将立即清除，请通过受限渠道交付并及时清理副本。
    </p>
    <template #footer>
      <Button label="取消下载" text @click="confirming = false" />
      <Button label="确认下载随机初始值" severity="danger" @click="confirmDownload" />
    </template>
  </Dialog>

  <Dialog
    v-else
    :visible="!runActive && !!accounts?.length"
    @update:visible="!$event && dismiss()"
    modal
    header="导入结果"
    :style="{ width: 'min(56rem, 94vw)' }"
  >
    <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
      <p class="font-medium">已创建 {{ accounts?.length }} 名用户。</p>
      <span v-if="randomAvailable" class="text-xs text-amber-700 dark:text-amber-300">
        随机初始值仅保留 5 分钟且下载一次后立即清除
      </span>
    </div>
    <DataTable
      :value="accounts ?? []"
      paginator
      :rows="10"
      :rowsPerPageOptions="[10, 20, 50]"
      stripedRows
      size="small"
      :pt="{ tableContainer: { class: 'overflow-auto' } }"
    >
      <Column field="id" header="用户 ID" style="width: 6rem" />
      <Column field="username" header="用户名" class="[overflow-wrap:anywhere]" />
      <Column field="nickname" header="昵称" class="[overflow-wrap:anywhere]" />
      <Column header="首次改密" style="width: 6rem">
        <template #body="{ data }">{{ data.need_change_password ? '需要' : '无需' }}</template>
      </Column>
    </DataTable>
    <div
      v-if="confirming"
      class="mt-3 rounded-lg border border-amber-300 bg-amber-50/70 p-3 dark:border-amber-700 dark:bg-amber-950/30"
    >
      <p class="text-sm leading-relaxed">
        下载文件含已确认创建账号的可读取随机初始值。文件保存在应用之外且无法撤回，下载启动后将立即清除内存凭据，请通过受限渠道交付并及时清理副本。
      </p>
      <div class="mt-2 flex flex-wrap gap-2">
        <Button label="取消下载" text @click="confirming = false" />
        <Button label="确认下载随机初始值" severity="danger" @click="confirmDownload" />
      </div>
    </div>
    <template #footer>
      <div class="flex flex-wrap gap-2">
        <Button label="下载账号 Excel" :disabled="busy || confirming" @click="deliver('excel')" />
        <Button label="复制账号 JSON" :disabled="busy || confirming" @click="deliver('json')" />
        <Button
          v-if="randomAvailable"
          label="下载随机初始值 Excel"
          severity="warn"
          :disabled="busy || confirming"
          @click="confirming = true"
        />
        <Button label="关闭" severity="secondary" @click="dismiss" />
      </div>
    </template>
  </Dialog>
</template>
