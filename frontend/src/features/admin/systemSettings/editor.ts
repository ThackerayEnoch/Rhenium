import { useNotify } from '@/shared/notify';
import { computed, onScopeDispose, ref, shallowReactive, watch, type Ref } from 'vue';
import { ApiError } from '@/api/errors';
import { useAuthSession } from '@/features/auth/injection';
import { refreshSavedPolicy } from '@/features/policy/queries';
import { refreshSitePresentation } from '@/features/site/sitePresentation';
import { useAdminActor, useAdminError } from '../requests';
import { listSettings, saveSetting, uploadBanner, type ConfigRow } from './api';
import { settingsGroups, type SettingsKey } from './groups';
import {
  compareSettings,
  editableValue,
  keepChanges,
  storedIssues,
  validationMessage,
  type SettingsValue,
} from './values';

interface GroupDraft {
  row: ConfigRow;
  draft: SettingsValue;
  conflict: boolean;
  latest?: ConfigRow;
  rereadFailed?: boolean;
  feedback?: string;
  error?: string;
}

export function useSettingsEditor(key: Ref<SettingsKey>) {
  const auth = useAuthSession();
  const actor = useAdminActor();
  const adminError = useAdminError();
  const notify = useNotify();
  const canView = computed(() => actor.permits('system_config:view'));
  const canEdit = computed(() => canView.value && actor.permits('system_config:update'));
  const groups = shallowReactive<Partial<Record<SettingsKey, GroupDraft>>>({});
  const busy = ref(false);
  const denied = ref(false);
  const readError = ref('');
  let generation = 0;

  const selected = computed(() => groups[key.value]);
  const persistable = computed(
    () => canEdit.value && !denied.value && !busy.value && !!selected.value,
  );
  const difference = computed(() => {
    const active = selected.value;
    if (!active?.latest) return [];
    return compareSettings(
      editableValue(key.value, active.row.value),
      active.draft,
      editableValue(key.value, active.latest.value),
    );
  });
  const write = computed(() => {
    const active = selected.value;
    if (!active) return;
    const row = active.latest ?? active.row;
    const value = active.latest
      ? keepChanges(
          key.value,
          editableValue(key.value, active.row.value),
          active.draft,
          editableValue(key.value, row.value),
        )
      : active.draft;
    return {
      row,
      value,
      issues: storedIssues(key.value, row.value),
      invalid: validationMessage(value),
      awaitingRead: active.conflict && (!active.latest || active.rereadFailed),
    };
  });
  const repair = computed(() => {
    const target = write.value;
    if (!target?.issues.length) return;
    return {
      raw: target.row.value,
      revision: target.row.revision,
      value: target.value,
      issues: target.issues,
      blocked: target.awaitingRead || !!target.invalid,
      invalid: target.invalid,
    };
  });

  function clear() {
    generation += 1;
    for (const group of settingsGroups) delete groups[group.key];
    busy.value = false;
    readError.value = '';
  }

  function handleReadDenied(error: ApiError) {
    clear();
    denied.value = true;
    notify.error(adminError(error));
  }

  async function load() {
    if (!canView.value || denied.value || busy.value) return;
    const request = generation;
    busy.value = true;
    readError.value = '';
    try {
      const rows = await listSettings();
      if (request !== generation) return;
      for (const group of settingsGroups) {
        const row = rows.find((entry) => entry.key === group.key);
        if (row && !groups[group.key]) {
          groups[group.key] = { row, draft: editableValue(group.key, row.value), conflict: false };
        }
      }
    } catch (error) {
      if (request !== generation) return;
      if (error instanceof ApiError && [401, 403].includes(error.status)) handleReadDenied(error);
      else {
        readError.value = adminError(error);
        notify.error(readError.value);
      }
    } finally {
      if (request === generation) busy.value = false;
    }
  }

  function updateDraft(next: SettingsValue) {
    const active = selected.value;
    if (!active || !persistable.value) return;
    groups[key.value] = { ...active, draft: next, feedback: undefined, error: undefined };
  }

  async function readConflict(group: SettingsKey, entry: GroupDraft, request: number) {
    try {
      const rows = await listSettings();
      if (request !== generation) return;
      const latest = rows.find((row) => row.key === group);
      if (!latest) throw new Error('配置已不存在');
      groups[group] = { ...entry, latest, conflict: true, rereadFailed: false, error: undefined };
    } catch (error) {
      if (request !== generation) return;
      if (error instanceof ApiError && [401, 403].includes(error.status)) handleReadDenied(error);
      else {
        const message = '无法重读服务器版本，草稿已保留。请重试读取。';
        groups[group] = { ...entry, conflict: true, rereadFailed: true, error: message };
        notify.error(message);
      }
    }
  }

  async function reread() {
    const active = selected.value;
    if (!persistable.value || !active?.conflict) return;
    const request = generation;
    busy.value = true;
    try {
      await readConflict(key.value, active, request);
    } finally {
      if (request === generation) busy.value = false;
    }
  }

  async function save(mode: 'normal' | 'conflict' | 'repair' = 'normal', revision?: string) {
    const group = key.value;
    const active = selected.value;
    const target = write.value;
    if (!persistable.value || !active || !target || target.awaitingRead) return;
    if (target.issues.length) {
      if (mode !== 'repair' || revision !== target.row.revision) return;
    } else if (mode !== (active.conflict ? 'conflict' : 'normal')) return;
    const { value, invalid } = target;
    if (invalid) {
      groups[group] = { ...active, error: invalid, feedback: undefined };
      notify.error(invalid);
      return;
    }

    const request = generation;
    busy.value = true;
    groups[group] = { ...active, feedback: undefined, error: undefined };
    try {
      const result = await saveSetting(group, value, target.row.revision);
      if (request !== generation) return;
      if (group === 'site.basic' || group === 'home.banners')
        void refreshSitePresentation(auth, true);
      void refreshSavedPolicy(auth, group);
      if (result.kind === 'receipt') {
        clear();
        denied.value = true;
        readError.value = '保存已确认。当前权限无法读取配置详情。';
        notify.success(readError.value);
        return;
      }
      groups[group] = {
        row: result.row,
        draft: editableValue(group, result.row.value),
        conflict: false,
        feedback: '设置已保存。',
      };
      notify.success('设置已保存。');
    } catch (error) {
      if (request !== generation) return;
      const draft = { ...active, feedback: undefined };
      if (error instanceof ApiError && error.status === 401) {
        handleReadDenied(error);
      } else if (error instanceof ApiError && error.status === 403) {
        clear();
        denied.value = true;
        readError.value = '保存被拒绝。请检查权限后重新进入设置。';
        notify.error(adminError(error));
      } else if (
        error instanceof ApiError &&
        error.status === 409 &&
        error.code === 'CONFIG_REVISION_CONFLICT'
      ) {
        const conflict = { ...draft, conflict: true, latest: undefined, error: undefined };
        groups[group] = conflict;
        notify.warn(error.serverMessage ?? '设置已被修改，请核对服务器版本。');
        await readConflict(group, conflict, request);
      } else {
        const message = adminError(error);
        groups[group] = { ...draft, error: message };
        notify.error(message);
      }
    } finally {
      if (request === generation) busy.value = false;
    }
  }

  async function upload(file: File, index: number) {
    const active = selected.value;
    if (!persistable.value || !active || !('items' in active.draft) || !active.draft.items[index])
      return;
    const items = active.draft.items;
    const group = key.value;
    const request = generation;
    busy.value = true;
    groups[group] = { ...active, error: undefined, feedback: undefined };
    try {
      const url = await uploadBanner(file);
      if (request !== generation) return;
      groups[group] = {
        ...active,
        draft: {
          items: items.map((item, position) =>
            position === index ? { ...item, image_url: url } : item,
          ),
        },
        feedback: '图片已上传。保存设置后将在首页显示。',
        error: undefined,
      };
      notify.success('图片已上传。保存设置后将在首页显示。');
    } catch (error) {
      if (request !== generation) return;
      if (error instanceof ApiError && (error.status === 401 || error.status === 403))
        handleReadDenied(error);
      else {
        const message = adminError(error);
        groups[group] = { ...active, error: message, feedback: undefined };
        notify.error(message);
      }
    } finally {
      if (request === generation) busy.value = false;
    }
  }

  watch(
    [() => actor.user.value?.id, canView, canEdit],
    () => {
      clear();
      denied.value = false;
      void load();
    },
    { immediate: true, flush: 'sync' },
  );
  onScopeDispose(clear);

  return {
    canView,
    canEdit,
    selected,
    busy,
    denied,
    readError,
    difference,
    repair,
    load,
    updateDraft,
    save,
    reread,
    upload,
  };
}
