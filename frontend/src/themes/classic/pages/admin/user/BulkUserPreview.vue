<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue';
import Button from 'primevue/button';
import Column from 'primevue/column';
import DataTable from 'primevue/datatable';
import Dialog from 'primevue/dialog';
import InputText from 'primevue/inputtext';
import ProgressBar from 'primevue/progressbar';
import Tag from 'primevue/tag';
import Textarea from 'primevue/textarea';
import { bulkModeLabels, type BulkEntry } from '@/features/admin/bulkUserSettings';
import { useAdminActor } from '@/features/admin/requests';
import {
  conflictFieldLabel,
  importChunkSize,
  type BulkPolicyOptions,
  type ChunkRunState,
  type ConflictField,
  type PreviewUser,
} from '@/features/admin/userImport';

const props = defineProps<{
  entry: BulkEntry;
  users: PreviewUser[];
  policy?: BulkPolicyOptions;
  busy: boolean;
  checkingConflicts: boolean;
  exportingDraft: boolean;
  inputError: string;
  batchError: string;
  draftActionError: string;
  rowFormatErrors: Map<number, string>;
  internalDuplicates: Map<number, ConflictField[]>;
  dbConflicts: Map<number, ConflictField[]>;
  preflightChecked: boolean;
  exportStale: boolean;
  lastExportedRevision: number | null;
  hasDraftPasswords: boolean;
  previewPasswordsExpired: boolean;
  retryRandomPasswordsReady: boolean;
  unavailable: boolean;
  unknownOutcome: boolean;
  manualReady: boolean;
  expiryInvalid: boolean;
  customReady: boolean;
  runState: ChunkRunState;
  retryableRows: PreviewUser[];
  getRowPassword: (id: number) => string;
}>();

const emit = defineEmits<{
  editField: [id: number, field: 'username' | 'nickname' | 'email' | 'student_no', value: string];
  removeRow: [id: number];
  removeDbConflicts: [];
  deduplicateInternal: [];
  regenerateRow: [id: number];
  regenerateAll: [];
  prepareRetryRandom: [];
  exportDraft: [];
  preflight: [];
  submit: [];
  retryRemaining: [];
  retryManual: [passwordsText: string];
  clearAll: [];
}>();

const showPasswords = ref(true);
const confirmDraftDialog = ref(false);
const editingCellValue = ref('');
const retryManualInput = ref('');
const retryManualFieldKey = ref(0);
const { user, permits } = useAdminActor();

function clearRetryManualInput() {
  retryManualInput.value = '';
  retryManualFieldKey.value += 1;
}

watch(
  [() => props.policy?.mode, () => props.runState.phase, user, () => permits('user:create')],
  clearRetryManualInput,
  { flush: 'sync' },
);
window.addEventListener('pagehide', clearRetryManualInput);
onScopeDispose(() => {
  clearRetryManualInput();
  window.removeEventListener('pagehide', clearRetryManualInput);
});

const isRandomMode = computed(() => props.policy?.mode === 'RANDOM_ALPHANUMERIC_10');
const isManualMode = computed(() => props.policy?.mode === 'MANUAL_PER_ROW');
const isOwnerDefaultMode = computed(() => props.policy?.mode === 'OWNER_DEFAULT');
const showOptionalColumns = computed(
  () =>
    props.entry === 'import' ||
    props.users.some((row) => Boolean(row.student_no?.trim() || row.email?.trim())),
);

const totalChunks = computed(() => Math.ceil(props.users.length / importChunkSize));
const progressPercent = computed(() => {
  if (!props.runState.totalRows) return 0;
  return Math.min(100, Math.round((props.runState.createdCount / props.runState.totalRows) * 100));
});

const canDraftExport = computed(
  () =>
    isRandomMode.value &&
    props.hasDraftPasswords &&
    props.users.length > 0 &&
    !props.draftActionError &&
    !props.busy &&
    !props.checkingConflicts &&
    !props.exportingDraft &&
    props.runState.phase !== 'halted',
);

const canSubmit = computed(
  () =>
    props.users.length > 0 &&
    !props.draftActionError &&
    !props.busy &&
    !props.checkingConflicts &&
    !props.exportingDraft &&
    !props.unknownOutcome &&
    props.runState.phase !== 'halted' &&
    (!isManualMode.value || props.manualReady) &&
    (!isOwnerDefaultMode.value || !props.unavailable) &&
    (props.policy?.mode !== 'CUSTOM_UNIFORM' || props.customReady),
);

watch([canDraftExport, () => props.busy], ([allowed, busy]) => {
  if (!allowed || busy) confirmDraftDialog.value = false;
});

function formatFields(fields: ConflictField[]): string {
  return fields.map(conflictFieldLabel).join('、');
}

function rowStatus(row: PreviewUser): {
  label: string;
  severity: 'success' | 'info' | 'warn' | 'danger' | 'secondary';
} {
  const exec = props.runState.rowStatuses[row.id];
  if (exec === 'created') return { label: '已创建', severity: 'success' };
  if (exec === 'failed') return { label: '导入失败', severity: 'danger' };
  if (exec === 'unknown') return { label: '结果未知', severity: 'warn' };
  if (exec === 'unsubmitted') return { label: '未提交', severity: 'secondary' };

  const formatErr = props.rowFormatErrors.get(row.id);
  if (formatErr) return { label: formatErr, severity: 'danger' };

  const dupes = props.internalDuplicates.get(row.id);
  if (dupes?.length) return { label: `批内重复（${formatFields(dupes)}）`, severity: 'danger' };

  const existing = props.dbConflicts.get(row.id);
  if (existing?.length)
    return { label: `库中已存在（${formatFields(existing)}）`, severity: 'warn' };

  if (props.preflightChecked) return { label: '预检通过', severity: 'success' };
  return { label: '待导入', severity: 'info' };
}

function onCellEditInit(event: { data: PreviewUser; field: string }) {
  if (props.busy) return;
  const field = event.field;
  if (field === 'username' || field === 'nickname' || field === 'email' || field === 'student_no') {
    editingCellValue.value = String(event.data[field] ?? '');
  }
}

function onCellEditComplete(event: { data: PreviewUser; field: string }) {
  if (props.busy) return;
  if (
    event.field === 'username' ||
    event.field === 'nickname' ||
    event.field === 'email' ||
    event.field === 'student_no'
  ) {
    emit('editField', event.data.id, event.field, editingCellValue.value);
  }
}

function confirmDraftExport() {
  if (!canDraftExport.value) return;
  confirmDraftDialog.value = false;
  emit('exportDraft');
}

function submitManualRetry() {
  if (props.busy || props.expiryInvalid || !props.retryableRows.length) return;
  const value = retryManualInput.value;
  clearRetryManualInput();
  emit('retryManual', value);
}
</script>

<template>
  <section
    class="rounded-xl border border-surface-200 bg-surface-0 p-4 shadow-xs dark:border-surface-700 dark:bg-surface-900 lg:p-5"
  >
    <div class="flex flex-wrap items-start justify-between gap-3">
      <div class="min-w-0 space-y-1">
        <div class="flex flex-wrap items-center gap-2">
          <h2 class="text-lg font-semibold text-surface-900 dark:text-surface-0">
            账号预览与导入 · 共 {{ users.length }} 个
          </h2>
          <Tag
            v-if="internalDuplicates.size > 0"
            severity="danger"
            :value="`批内重复 ${internalDuplicates.size} 行`"
          />
          <Tag
            v-if="dbConflicts.size > 0"
            severity="warn"
            :value="`库内冲突 ${dbConflicts.size} 行`"
          />
          <Tag
            v-if="
              users.length > 0 &&
              preflightChecked &&
              dbConflicts.size === 0 &&
              internalDuplicates.size === 0
            "
            severity="success"
            value="冲突预检通过"
          />
        </div>
        <dl
          v-if="policy"
          class="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-color"
        >
          <div class="flex items-center gap-1">
            <dt class="font-medium">初始化方式：</dt>
            <dd>{{ bulkModeLabels[policy.mode] }}</dd>
          </div>
          <div class="flex items-center gap-1">
            <dt class="font-medium">过期时间：</dt>
            <dd>{{ policy.expiryText }}</dd>
          </div>
          <div class="flex items-center gap-1">
            <dt class="font-medium">首次改密：</dt>
            <dd>{{ policy.firstChange ? '需要' : '无需' }}</dd>
          </div>
          <div v-if="lastExportedRevision !== null && !exportStale" class="flex items-center gap-1">
            <Tag severity="info" value="已导出当前草稿（未创建）" />
          </div>
        </dl>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <Button
          v-if="isRandomMode"
          :label="showPasswords ? '隐藏密码' : '显示密码'"
          :icon="showPasswords ? 'pi pi-eye-slash' : 'pi pi-eye'"
          severity="secondary"
          size="small"
          outlined
          :disabled="busy || !hasDraftPasswords"
          @click="showPasswords = !showPasswords"
        />
        <Button
          v-if="isRandomMode"
          label="全部刷新密码"
          icon="pi pi-refresh"
          severity="secondary"
          size="small"
          outlined
          :disabled="busy || !hasDraftPasswords || runState.phase === 'halted'"
          @click="emit('regenerateAll')"
        />
        <Button
          v-if="isRandomMode"
          label="导出待导入草稿 Excel"
          icon="pi pi-file-excel"
          severity="info"
          size="small"
          outlined
          :loading="exportingDraft"
          :disabled="!canDraftExport"
          @click="confirmDraftDialog = true"
        />
        <Button
          v-if="internalDuplicates.size > 0"
          label="一键去重（保留首行）"
          icon="pi pi-filter-slash"
          severity="danger"
          size="small"
          outlined
          :disabled="busy"
          @click="emit('deduplicateInternal')"
        />
        <Button
          v-if="dbConflicts.size > 0"
          label="一键移除库内冲突行"
          icon="pi pi-trash"
          severity="warn"
          size="small"
          outlined
          :disabled="busy"
          @click="emit('removeDbConflicts')"
        />
        <Button
          label="检测冲突"
          icon="pi pi-search"
          severity="secondary"
          size="small"
          outlined
          :loading="checkingConflicts"
          :disabled="
            busy || !users.length || !!batchError || expiryInvalid || runState.phase === 'halted'
          "
          @click="emit('preflight')"
        />
        <Button
          label="清空列表"
          icon="pi pi-times"
          severity="secondary"
          size="small"
          text
          :disabled="busy || !users.length"
          @click="emit('clearAll')"
        />
        <Button
          :label="totalChunks > 1 ? `确认分片导入（${users.length} 人）` : '确认导入'"
          icon="pi pi-check"
          severity="primary"
          size="small"
          :loading="busy"
          :disabled="!canSubmit"
          @click="emit('submit')"
        />
      </div>
    </div>

    <div
      v-if="exportStale && isRandomMode && users.length > 0"
      role="alert"
      class="mt-3 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-amber-300 bg-amber-50/80 px-3 py-2 text-sm text-amber-900 dark:border-amber-700 dark:bg-amber-950/40 dark:text-amber-200"
    >
      <span>草稿列表、随机密码或策略设置已变更，上次导出的草稿 Excel 已过期，请重新导出。</span>
      <Button
        label="重新导出草稿"
        size="small"
        severity="warn"
        outlined
        :disabled="!canDraftExport"
        @click="confirmDraftDialog = true"
      />
    </div>

    <div
      v-if="users.length > importChunkSize && runState.phase === 'idle'"
      role="note"
      class="mt-3 rounded-lg border border-sky-200 bg-sky-50/70 px-3 py-2 text-xs text-sky-900 dark:border-sky-800 dark:bg-sky-950/30 dark:text-sky-200"
    >
      当前共 {{ users.length }} 名用户，将按每片 {{ importChunkSize }} 人顺序分
      {{ totalChunks }} 片提交。提交前会先执行全量冲突预检；自第 101
      行起跨分片无法整批回滚，若中途失败或超时将立即停止后续分片。
    </div>

    <div
      v-if="inputError || (batchError && users.length > 0)"
      role="alert"
      class="mt-3 rounded-lg border border-red-200 bg-red-50/80 px-3 py-2 text-sm text-red-800 dark:border-red-800 dark:bg-red-950/40 dark:text-red-200"
    >
      {{ inputError || batchError }}
    </div>

    <div
      v-if="runState.active || runState.phase === 'halted'"
      class="mt-3 space-y-2 rounded-lg border border-surface-200 bg-surface-50 p-3 dark:border-surface-700 dark:bg-surface-800/50"
    >
      <div class="flex flex-wrap items-center justify-between gap-2 text-sm">
        <span v-if="runState.phase === 'preflight'" class="font-medium">
          正在执行全量冲突预检（共 {{ runState.totalRows }} 行）…
        </span>
        <span v-else-if="runState.phase === 'importing'" class="font-medium">
          正在分片导入：第 {{ runState.currentChunk }} / {{ runState.totalChunks }} 片 · 已创建
          {{ runState.createdCount }} / {{ runState.totalRows }} 人
        </span>
        <span v-else class="font-medium text-red-700 dark:text-red-300">
          {{ runState.haltReason }}
        </span>
        <div class="flex flex-wrap items-center gap-2 text-xs">
          <Tag severity="success" :value="`已创建 ${runState.createdCount}`" />
          <Tag
            v-if="runState.failedCount > 0"
            severity="danger"
            :value="`失败 ${runState.failedCount}`"
          />
          <Tag
            v-if="runState.unknownCount > 0"
            severity="warn"
            :value="`结果未知 ${runState.unknownCount}`"
          />
          <Tag
            v-if="runState.unsubmittedCount > 0"
            severity="secondary"
            :value="`未提交 ${runState.unsubmittedCount}`"
          />
        </div>
      </div>
      <ProgressBar :value="progressPercent" :showValue="true" style="height: 0.75rem" />

      <div
        v-if="runState.phase === 'halted' && retryableRows.length > 0 && isManualMode"
        class="space-y-2 rounded-lg border border-amber-300 bg-amber-50/60 p-3 dark:border-amber-700 dark:bg-amber-950/30"
      >
        <p class="text-xs font-medium text-amber-900 dark:text-amber-200">
          手动密码已在停机后清除。请按以下不可编辑的待重试清单顺序重新输入
          {{ retryableRows.length }} 行密码（仅含「失败」与「未提交」行，顺序：{{
            retryableRows[0]?.username
          }}
          <template v-if="retryableRows.length > 1">
            ~ {{ retryableRows[retryableRows.length - 1]?.username }}
          </template>
          ）：
        </p>
        <Textarea
          :key="retryManualFieldKey"
          v-model="retryManualInput"
          aria-label="重试逐行密码"
          :rows="4"
          class="w-full font-mono text-sm"
          :placeholder="`按顺序输入 ${retryableRows.length} 行密码（每行一个，提交后立即清空）`"
          autocomplete="off"
          spellcheck="false"
          :disabled="busy"
        />
        <div class="flex flex-wrap justify-end gap-2">
          <Button
            :label="`绑定重试密码并重新导入（${retryableRows.length} 人）`"
            icon="pi pi-replay"
            severity="warn"
            size="small"
            :disabled="busy || expiryInvalid || !retryManualInput.trim()"
            @click="submitManualRetry"
          />
        </div>
      </div>

      <div
        v-else-if="runState.phase === 'halted' && retryableRows.length > 0"
        class="flex flex-wrap items-center justify-between gap-2 pt-1"
      >
        <span class="text-xs text-muted-color">
          <template v-if="isRandomMode && previewPasswordsExpired">
            待重试行的随机密码已因到期或下载而清理；如需重试请先重新生成随机密码，不可静默重抽。
          </template>
          <template v-else>
            重试仅提交「失败」与「未提交」行并重新执行全量预检，不会重复提交已创建或结果未知的行。
          </template>
        </span>
        <div class="flex flex-wrap items-center gap-2">
          <Button
            v-if="isRandomMode && previewPasswordsExpired"
            label="为待重试行重新生成随机密码"
            icon="pi pi-refresh"
            severity="info"
            size="small"
            outlined
            :disabled="busy"
            @click="emit('prepareRetryRandom')"
          />
          <Button
            :label="`仅重试失败与未提交行（${retryableRows.length} 人）`"
            icon="pi pi-replay"
            severity="warn"
            size="small"
            :disabled="
              busy ||
              expiryInvalid ||
              (isRandomMode && !retryRandomPasswordsReady) ||
              (policy?.mode === 'CUSTOM_UNIFORM' && !customReady)
            "
            @click="emit('retryRemaining')"
          />
        </div>
      </div>
    </div>

    <div v-if="users.length > 0" class="mt-4">
      <DataTable
        :value="users"
        :editMode="busy || runState.phase === 'halted' ? undefined : 'cell'"
        dataKey="id"
        :loading="busy || checkingConflicts"
        :paginator="users.length > 10"
        :rows="20"
        :rowsPerPageOptions="[10, 20, 50, 100]"
        size="small"
        stripedRows
        class="min-w-0"
        :pt="{ tableContainer: { class: 'overflow-auto' } }"
        @cell-edit-init="onCellEditInit"
        @cell-edit-complete="onCellEditComplete"
      >
        <Column header="序号" style="width: 4.5rem">
          <template #body="{ index }">{{ index + 1 }}</template>
        </Column>

        <Column
          v-if="isManualMode"
          field="username"
          header="用户名"
          class="[overflow-wrap:anywhere]"
        />
        <Column v-else field="username" header="用户名" class="[overflow-wrap:anywhere]">
          <template #editor>
            <InputText v-model="editingCellValue" size="small" class="w-full" />
          </template>
        </Column>

        <Column field="nickname" header="昵称" class="[overflow-wrap:anywhere]">
          <template #body="{ data }">{{ data.nickname || '—' }}</template>
          <template #editor>
            <InputText v-model="editingCellValue" size="small" class="w-full" />
          </template>
        </Column>

        <Column
          v-if="showOptionalColumns"
          field="student_no"
          header="学号"
          class="[overflow-wrap:anywhere]"
        >
          <template #body="{ data }">{{ data.student_no || '—' }}</template>
          <template #editor>
            <InputText v-model="editingCellValue" size="small" class="w-full" />
          </template>
        </Column>

        <Column
          v-if="showOptionalColumns"
          field="email"
          header="邮箱"
          class="[overflow-wrap:anywhere]"
        >
          <template #body="{ data }">{{ data.email || '—' }}</template>
          <template #editor>
            <InputText v-model="editingCellValue" size="small" class="w-full" />
          </template>
        </Column>

        <Column header="初始密码" style="min-width: 11rem">
          <template #body="{ data }">
            <div v-if="isRandomMode" class="flex items-center gap-1.5">
              <code
                v-if="getRowPassword(data.id)"
                class="rounded bg-surface-100 px-1.5 py-0.5 font-mono text-xs dark:bg-surface-800"
              >
                {{ showPasswords ? getRowPassword(data.id) : '••••••••••' }}
              </code>
              <span v-else class="text-xs text-muted-color">—</span>
              <Button
                v-if="getRowPassword(data.id)"
                icon="pi pi-refresh"
                text
                rounded
                size="small"
                severity="secondary"
                aria-label="刷新该行随机密码"
                :disabled="busy || runState.phase === 'halted'"
                @click="emit('regenerateRow', data.id)"
              />
            </div>
            <span v-else-if="isOwnerDefaultMode" class="text-xs text-muted-color">
              服务端默认密码（不展示）
            </span>
            <span v-else-if="isManualMode" class="text-xs text-muted-color">
              ••••••••（已绑定）
            </span>
            <span v-else class="text-xs text-muted-color">自定义统一密码（已隐藏）</span>
          </template>
        </Column>

        <Column header="状态" style="min-width: 9rem">
          <template #body="{ data }">
            <Tag :severity="rowStatus(data).severity" :value="rowStatus(data).label" />
          </template>
        </Column>

        <Column header="操作" style="width: 4.5rem">
          <template #body="{ data }">
            <Button
              icon="pi pi-trash"
              text
              rounded
              size="small"
              severity="danger"
              aria-label="移除预览行"
              :disabled="busy || runState.phase === 'halted'"
              @click="emit('removeRow', data.id)"
            />
          </template>
        </Column>
      </DataTable>
    </div>

    <div
      v-else
      class="mt-4 flex flex-col items-center justify-center rounded-lg border border-dashed border-surface-300 py-8 text-sm text-muted-color dark:border-surface-700"
    >
      <i class="pi pi-users mb-2 text-2xl opacity-60" aria-hidden="true" />
      <p>
        {{
          entry === 'generate'
            ? '尚未录入待导入账号，请在上方逐行粘贴用户名。'
            : '尚未解析待导入账号，请先选择并解析 Excel 文件。'
        }}
      </p>
    </div>
  </section>

  <Dialog
    :visible="confirmDraftDialog && canDraftExport"
    modal
    header="导出待导入草稿 Excel（未创建）"
    :style="{ width: 'min(34rem, 94vw)' }"
    @update:visible="!$event && (confirmDraftDialog = false)"
  >
    <p class="text-sm leading-relaxed text-surface-700 dark:text-surface-200">
      当前列表中的 {{ users.length }} 个账号<strong>尚未导入系统（未创建草稿）</strong>。导出的
      Excel
      文件包含明文随机初始密码且保存在应用之外、无法撤回，请通过受限渠道保管并在后续修改列表或策略后重新导出。
    </p>
    <template #footer>
      <Button label="取消导出" text @click="confirmDraftDialog = false" />
      <Button label="确认导出草稿 Excel" severity="info" @click="confirmDraftExport" />
    </template>
  </Dialog>
</template>
