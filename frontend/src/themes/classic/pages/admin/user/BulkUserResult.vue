<script setup lang="ts">
import { ref, watch } from 'vue';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import Dialog from 'primevue/dialog';
import type { useBulkUserResult } from '@/features/admin/bulkUserResult';

const props = defineProps<{ result: ReturnType<typeof useBulkUserResult> }>();
const { accounts, randomAvailable, busy, message, error, clear, deliver } = props.result;
const confirming = ref(false);

watch(randomAvailable, (available) => {
  if (!available) confirming.value = false;
});

async function confirmDownload() {
  if (!confirming.value || busy.value) return;
  confirming.value = false;
  await deliver('random');
}
</script>

<template>
  <p v-if="error && !accounts" role="alert">{{ error }}</p>
  <Dialog
    :visible="!!accounts"
    @update:visible="!$event && clear()"
    modal
    header="导入结果"
    :style="{ width: 'min(55rem, 94vw)' }"
  >
    <p>已创建 {{ accounts?.length }} 名用户。</p>
    <DataTable :value="accounts ?? []" paginator :rows="10" stripedRows>
      <Column field="username" header="用户名" />
      <Column field="nickname" header="昵称" />
    </DataTable>
    <p v-if="error" role="alert">{{ error }}</p>
    <p v-else-if="message" role="status">{{ message }}</p>
    <div v-if="confirming" class="mt-3 rounded border p-3">
      <p>下载文件含可读取的随机初始值。文件保存在应用之外，请通过受限渠道交付并及时清理副本。</p>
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
        <Button label="关闭" severity="secondary" @click="clear" />
      </div>
    </template>
  </Dialog>
</template>
