import { useNotify } from '@/shared/notify';
import { reactive, ref, toRef } from 'vue';
import { ApiError, isAuthHandled } from '@/api/errors';
import { useFeaturePolicy } from '@/features/policy/queries';
import type { CreateIssue, Issue } from './api';
import { issueError } from './api';
import { useIssueImages } from './images';

export function useIssueForm(
  initial: Issue | undefined,
  save: (value: CreateIssue) => Promise<boolean>,
  manage = false,
) {
  const formData = reactive({
    title: initial?.title ?? '',
    description: initial?.description ?? '',
    tag_ids: initial?.tags.map(({ id }) => id) ?? [],
    priority: initial?.priority ?? 0,
  });
  const errors = reactive({ title: '', description: '' });
  const submitting = ref(false);
  const error = ref('');
  const notify = useNotify();
  const images = useIssueImages();
  const policy = useFeaturePolicy();

  function validateField(field: keyof typeof errors) {
    const text = formData[field];
    if (field === 'title') {
      errors.title = !text.trim()
        ? '标题不能为空'
        : [...text.trim()].length > 64 || text.includes('\0')
          ? '标题最多 64 个字符，且须符合反馈格式。'
          : '';
    } else {
      errors.description =
        text.includes('\0') || [...text].length > 10_000
          ? '详细描述最多 10,000 个字符，且须符合反馈格式。'
          : '';
    }
  }

  async function submit() {
    if (submitting.value) return false;
    error.value = '';
    validateField('title');
    validateField('description');
    if (errors.title || errors.description) {
      notify.error(errors.title || errors.description);
      return false;
    }
    if (formData.tag_ids.length > 10) {
      error.value = '最多选择 10 个标签。';
      notify.error(error.value);
      return false;
    }
    const policyStatus = policy.state('allow_issue_feedback').value;
    const managerEdit = Boolean(initial && manage);
    if (
      (!managerEdit && policyStatus !== 'open') ||
      (images.hasPending(formData.description) && policyStatus !== 'open')
    ) {
      error.value =
        policyStatus === 'failed' ? '暂时无法读取反馈设置，请重试。' : '当前暂不允许提交问题反馈。';
      notify.error(error.value);
      return false;
    }
    submitting.value = true;
    try {
      if (!(await images.upload(toRef(formData, 'description')))) return false;
      validateField('description');
      if (errors.description) {
        notify.error(errors.description);
        return false;
      }
      return await save({
        title: formData.title.trim(),
        description: formData.description,
        tag_ids: formData.tag_ids,
        priority: formData.priority,
      });
    } catch (reason) {
      if (isAuthHandled(reason)) return;
      if (
        reason instanceof ApiError &&
        reason.status === 403 &&
        reason.code === 'FEATURE_DISABLED'
      ) {
        void policy.reject('allow_issue_feedback');
      }
      error.value = issueError(reason, '无法保存反馈，请检查输入并重试。');
      notify.error(error.value);
      return false;
    } finally {
      submitting.value = false;
    }
  }

  return {
    formData,
    errors,
    error,
    submitting,
    images,
    policyStatus: policy.state('allow_issue_feedback'),
    retryPolicy: policy.retry,
    validateField,
    submit,
  };
}
