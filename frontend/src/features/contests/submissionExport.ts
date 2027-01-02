import { computed, onScopeDispose, ref, watch } from 'vue';
import { useApiClient } from '@/api/client';
import { apiErrorMessage, isAuthHandled } from '@/api/errors';
import { canOpenAdminPage, hasAdminPermission } from '@/features/admin/access';
import {
  exportContestSubmissions,
  type ContestSubmissionExportScope,
} from '@/features/admin/contestApi';
import type { AuthUser } from '@/features/auth/session';
import { useNotify } from '@/shared/notify';

const MAX_TITLE_SEGMENT_CHARS = 60;

export function canExportContestSubmissions(
  user: AuthUser | null,
  canManage: boolean | undefined,
): boolean {
  if (!canManage || !user) return false;
  const hasContestAdminRead =
    canOpenAdminPage(user, 'ContestStats') ||
    user.perms.some((code) => code.startsWith('contest:update:'));
  return hasContestAdminRead && hasAdminPermission(user, 'submission:view:all');
}

const UNSAFE_FILENAME_CHARS = new Set(['<', '>', ':', '"', '/', '\\', '|', '?', '*']);

function sanitizeFilenameSegment(raw: string): string {
  let mapped = '';
  for (const ch of raw) {
    const code = ch.codePointAt(0) ?? 0;
    if (code <= 0x1f || code === 0x7f || UNSAFE_FILENAME_CHARS.has(ch)) {
      mapped += '_';
    } else {
      mapped += ch;
    }
  }
  return mapped
    .replace(/\s+/g, '_')
    .replace(/_+/g, '_')
    .replace(/^[._-]+|[._-]+$/g, '');
}

export function buildSubmissionExportFilename(
  contestId: number,
  contestTitle: string | undefined,
  scope: ContestSubmissionExportScope,
): string {
  const sanitized = sanitizeFilenameSegment(contestTitle ?? '');
  const safeTitle = [...sanitized]
    .slice(0, MAX_TITLE_SEGMENT_CHARS)
    .join('')
    .replace(/[._-]+$/g, '');
  const label = safeTitle || `竞赛${contestId}`;
  const scopeLabel = scope === 'ac' ? '仅AC' : '全部';
  return `比赛提交_${label}_${scopeLabel}.zip`;
}

function isAbortError(reason: unknown): boolean {
  return (
    (reason instanceof DOMException && reason.name === 'AbortError') ||
    (typeof reason === 'object' &&
      reason !== null &&
      'name' in reason &&
      reason.name === 'AbortError')
  );
}

function downloadBlob(blob: Blob, filename: string) {
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  link.style.display = 'none';
  document.body.append(link);
  try {
    link.click();
  } finally {
    link.remove();
    window.setTimeout(() => URL.revokeObjectURL(url), 0);
  }
}

export function useContestSubmissionExport(
  contestId: () => number | undefined,
  contestTitle: () => string | undefined,
) {
  const client = useApiClient();
  const notify = useNotify();
  const exportingScope = ref<ContestSubmissionExportScope | null>(null);
  const exporting = computed(() => exportingScope.value !== null);

  let controller: AbortController | null = null;
  let generation = 0;
  let disposed = false;

  function cancel() {
    generation += 1;
    if (controller) {
      const current = controller;
      controller = null;
      current.abort();
    }
    exportingScope.value = null;
  }

  watch(contestId, () => cancel(), { flush: 'sync' });
  onScopeDispose(() => {
    disposed = true;
    cancel();
  });

  async function exportScope(scope: ContestSubmissionExportScope) {
    const id = contestId();
    if (id === undefined || exportingScope.value !== null || disposed) return;

    const currentGeneration = ++generation;
    const activeController = new AbortController();
    controller = activeController;
    exportingScope.value = scope;

    try {
      const blob = await exportContestSubmissions(id, scope, {
        signal: activeController.signal,
        client,
      });
      if (disposed || currentGeneration !== generation || activeController.signal.aborted) return;
      downloadBlob(blob, buildSubmissionExportFilename(id, contestTitle(), scope));
    } catch (reason) {
      if (
        disposed ||
        currentGeneration !== generation ||
        activeController.signal.aborted ||
        isAbortError(reason)
      ) {
        return;
      }
      if (isAuthHandled(reason)) return;
      notify.error('导出失败', apiErrorMessage(reason, '导出比赛提交失败，请稍后重试'));
    } finally {
      if (controller === activeController) controller = null;
      if (!disposed && currentGeneration === generation) exportingScope.value = null;
    }
  }

  return {
    exporting,
    exportingScope,
    exportScope,
    cancel,
  };
}
