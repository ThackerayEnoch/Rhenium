import { useApiClient } from '@/api/client';
import { computed, onScopeDispose, reactive, ref, shallowReactive, watch } from 'vue';
import { ApiError, isAuthHandled } from '@/api/errors';
import { useAuthSession } from '@/features/auth/injection';
import { refreshSavedPolicy } from '@/features/policy/queries';
import { refreshSitePresentation } from '@/features/site/sitePresentation';
import { useNotify } from '@/shared/notify';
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
}

function draftFrom(key: SettingsKey, row: ConfigRow): GroupDraft {
  return { row, draft: editableValue(key, row.value), conflict: false };
}

function isDenied(reason: unknown): reason is ApiError {
  return reason instanceof ApiError && (reason.status === 401 || reason.status === 403);
}

export function useSettingsEditor() {
  const client = useApiClient();
  const auth = useAuthSession();
  const actor = useAdminActor();
  const adminError = useAdminError();
  const notify = useNotify();
  const canView = computed(() => actor.permits('system_config:view'));
  const canEdit = computed(
    () => actor.permits('system_config:view') && actor.permits('system_config:update'),
  );
  const groups = shallowReactive<Partial<Record<SettingsKey, GroupDraft>>>({});
  const busyGroups = reactive<Record<SettingsKey, boolean>>({
    'site.basic': false,
    'home.banners': false,
    'auth.policy': false,
    'site.features': false,
  });
  const loading = ref(false);
  const denied = ref(true);
  const readError = ref('');
  let authGeneration = 0;

  function persistable(key: SettingsKey) {
    return canEdit.value && !denied.value && !busyGroups[key] && !!groups[key];
  }

  function differenceFor(key: SettingsKey) {
    const active = groups[key];
    if (!active?.latest) return [];
    return compareSettings(
      editableValue(key, active.row.value),
      active.draft,
      editableValue(key, active.latest.value),
    );
  }

  function writeFor(key: SettingsKey) {
    const active = groups[key];
    if (!active) return;
    const row = active.latest ?? active.row;
    const value = active.latest
      ? keepChanges(
          key,
          editableValue(key, active.row.value),
          active.draft,
          editableValue(key, row.value),
        )
      : active.draft;
    return {
      row,
      value,
      issues: storedIssues(key, row.value),
      invalid: validationMessage(value),
      awaitingRead: active.conflict && (!active.latest || active.rereadFailed),
    };
  }

  function repairFor(key: SettingsKey) {
    const target = writeFor(key);
    if (!target?.issues.length) return;
    return {
      raw: target.row.value,
      revision: target.row.revision,
      value: target.value,
      issues: target.issues,
      blocked: target.awaitingRead || !!target.invalid,
      invalid: target.invalid,
    };
  }

  function invalidateAuthorization() {
    authGeneration += 1;
    denied.value = true;
    for (const { key } of settingsGroups) {
      delete groups[key];
      busyGroups[key] = false;
    }
    loading.value = false;
    readError.value = '';
  }

  function handleDenied(reason: ApiError, messageForPage = '') {
    invalidateAuthorization();
    readError.value = messageForPage;
    notify.error(adminError(reason));
  }

  async function loadForAuthorization() {
    if (!canView.value || loading.value) return;
    const requestAuthGen = authGeneration;
    loading.value = true;
    readError.value = '';
    try {
      const rows = await listSettings(client);
      if (requestAuthGen !== authGeneration) return;
      for (const { key } of settingsGroups) {
        const row = rows.find((entry) => entry.key === key);
        if (row && !groups[key]) groups[key] = draftFrom(key, row);
      }
      denied.value = false;
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      if (requestAuthGen !== authGeneration) return;
      if (isDenied(reason)) handleDenied(reason);
      else {
        denied.value = false;
        readError.value = adminError(reason);
        notify.error(readError.value);
      }
    } finally {
      if (requestAuthGen === authGeneration) loading.value = false;
    }
  }

  function load() {
    if (!denied.value) return loadForAuthorization();
  }

  function updateDraft(key: SettingsKey, next: SettingsValue) {
    const active = groups[key];
    if (active && persistable(key)) groups[key] = { ...active, draft: next };
  }

  async function readConflict(key: SettingsKey, entry: GroupDraft, requestAuthGen: number) {
    try {
      const rows = await listSettings(client);
      if (requestAuthGen !== authGeneration) return;
      const latest = rows.find((row) => row.key === key);
      if (!latest) throw new Error('配置已不存在');
      groups[key] = { ...entry, latest, conflict: true, rereadFailed: false };
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      if (requestAuthGen !== authGeneration) return;
      if (isDenied(reason)) handleDenied(reason);
      else {
        groups[key] = { ...entry, conflict: true, rereadFailed: true };
        notify.error('无法重读服务器版本，草稿已保留。请重试读取。');
      }
    }
  }

  async function reread(key: SettingsKey) {
    const active = groups[key];
    if (!persistable(key) || !active?.conflict) return;
    const requestAuthGen = authGeneration;
    busyGroups[key] = true;
    try {
      await readConflict(key, active, requestAuthGen);
    } finally {
      if (requestAuthGen === authGeneration) busyGroups[key] = false;
    }
  }

  async function save(
    key: SettingsKey,
    mode: 'normal' | 'conflict' | 'repair' = 'normal',
    revision?: string,
  ) {
    const active = groups[key];
    const target = writeFor(key);
    if (!persistable(key) || !active || !target || target.awaitingRead) return;
    if (target.issues.length) {
      if (mode !== 'repair' || revision !== target.row.revision) return;
    } else if (mode !== (active.conflict ? 'conflict' : 'normal')) return;
    if (target.invalid) {
      notify.error(target.invalid);
      return;
    }

    const requestAuthGen = authGeneration;
    busyGroups[key] = true;
    try {
      const result = await saveSetting(key, target.value, target.row.revision, client);
      if (requestAuthGen !== authGeneration) return;
      if (result.kind === 'receipt') {
        invalidateAuthorization();
        readError.value = '保存已确认。当前权限无法读取配置详情。';
        notify.success(readError.value);
      } else {
        groups[key] = draftFrom(key, result.row);
        notify.success('设置已保存。');
      }
      if (key === 'site.basic' || key === 'home.banners')
        void refreshSitePresentation(auth, client, true);
      void refreshSavedPolicy(auth, key, client);
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      if (requestAuthGen !== authGeneration) return;
      if (isDenied(reason)) {
        handleDenied(reason, reason.status === 403 ? '保存被拒绝。请检查权限后重新进入设置。' : '');
      } else if (
        reason instanceof ApiError &&
        reason.status === 409 &&
        reason.code === 'CONFIG_REVISION_CONFLICT'
      ) {
        const conflict = { ...active, conflict: true, latest: undefined, rereadFailed: false };
        groups[key] = conflict;
        notify.warn(reason.serverMessage ?? '设置已被修改，请核对服务器版本。');
        await readConflict(key, conflict, requestAuthGen);
      } else {
        notify.error(adminError(reason));
      }
    } finally {
      if (requestAuthGen === authGeneration) busyGroups[key] = false;
    }
  }

  async function upload(key: SettingsKey, file: File, index: number) {
    const active = groups[key];
    if (
      key !== 'home.banners' ||
      !persistable(key) ||
      !active ||
      !('items' in active.draft) ||
      !active.draft.items[index]
    )
      return;
    const items = active.draft.items;
    const requestAuthGen = authGeneration;
    busyGroups[key] = true;
    try {
      const url = await uploadBanner(file, client);
      if (requestAuthGen !== authGeneration) return;
      groups[key] = {
        ...active,
        draft: {
          items: items.map((item, position) =>
            position === index ? { ...item, image_url: url } : item,
          ),
        },
      };
      notify.success('图片已上传。保存设置后将在首页显示。');
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      if (requestAuthGen !== authGeneration) return;
      if (isDenied(reason)) handleDenied(reason);
      else notify.error(adminError(reason));
    } finally {
      if (requestAuthGen === authGeneration) busyGroups[key] = false;
    }
  }

  watch(
    [() => actor.user.value?.id, canView, canEdit],
    () => {
      invalidateAuthorization();
      void loadForAuthorization();
    },
    { immediate: true, flush: 'sync' },
  );
  onScopeDispose(invalidateAuthorization);

  return {
    canView,
    canEdit,
    groups,
    busyGroups,
    loading,
    denied,
    readError,
    differenceFor,
    repairFor,
    load,
    updateDraft,
    save,
    reread,
    upload,
  };
}
