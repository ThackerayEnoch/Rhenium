import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { onScopeDispose, ref } from 'vue';
import { renderSafeMarkdown } from '@/features/portal/markdown';
import { ApiError, isAuthHandled } from '@/api/errors';
import { useFeaturePolicy } from '@/features/policy/queries';
import { issueError, uploadIssueImage } from './api';

export function isIssueImage(src: string) {
  return /^\/api\/uploads\/issue\/[A-Za-z0-9_-]+\.(?:jpe?g|png|gif|webp)$/i.test(src);
}

export function renderIssueMarkdown(source: string) {
  return renderSafeMarkdown(source, isIssueImage);
}

export function useIssueImages() {
  const client = useApiClient();
  const files = new Map<string, File>();
  const error = ref('');
  const notify = useNotify();
  const policy = useFeaturePolicy();
  let revision = 0;

  function stage(filesToStage: File[], callback: (urls: string[]) => void) {
    error.value = '';
    const urls: string[] = [];
    for (const file of filesToStage) {
      if (!file.name.trim() || !/^image\/(?:jpeg|png|gif|webp)$/.test(file.type)) {
        error.value = '请选择 JPG、PNG、GIF 或 WebP 图片。';
        notify.error(error.value);
        continue;
      }
      const url = URL.createObjectURL(file);
      files.set(url, file);
      urls.push(url);
    }
    callback(urls);
  }

  function referencedFiles(content: string) {
    return [...files].filter(([url]) => content.includes(url));
  }

  async function upload(content: { value: string }) {
    error.value = '';
    const current = revision;
    for (const [url, file] of referencedFiles(content.value)) {
      if (!content.value.includes(url)) continue;
      try {
        const result = await uploadIssueImage(file, client);
        if (revision !== current) return false;
        if (!isIssueImage(result.url)) throw new Error('Unexpected issue image URL');
        content.value = content.value.replaceAll(url, result.url);
        URL.revokeObjectURL(url);
        files.delete(url);
      } catch (reason) {
        if (isAuthHandled(reason)) return false;
        if (
          reason instanceof ApiError &&
          reason.status === 403 &&
          reason.code === 'FEATURE_DISABLED'
        ) {
          void policy.reject('allow_issue_feedback');
        }
        if (revision === current) {
          error.value = issueError(reason, '图片上传失败，请重试。');
          notify.error(error.value);
        }
        return false;
      }
    }
    return true;
  }

  function clear() {
    revision += 1;
    for (const url of files.keys()) URL.revokeObjectURL(url);
    files.clear();
    error.value = '';
  }

  onScopeDispose(clear);

  return {
    stage,
    upload,
    clear,
    hasPending: (content: string) => referencedFiles(content).length > 0,
    error,
    render: (source: string) => renderSafeMarkdown(source, isIssueImage, (url) => files.has(url)),
  };
}
