import { expect, it } from 'vite-plus/test';
import {
  compareSettings,
  editableValue,
  keepChanges,
  storedIssues,
  validationMessage,
} from './values';

it('keeps server-only changes when the editor explicitly rebases their draft', () => {
  const previous = editableValue('site.basic', { site_name: '原名', subtitle: '旧副标题' });
  const draft = editableValue('site.basic', { site_name: '本地改名', subtitle: '旧副标题' });
  const latest = editableValue('site.basic', {
    site_name: '服务器新名字',
    subtitle: '新副标题',
    footer: '新页脚',
  });

  expect(compareSettings(previous, draft, latest)).toEqual([
    {
      field: 'site_name',
      label: '站点名称',
      previous: '原名',
      mine: '本地改名',
      saved: '服务器新名字',
      keepsMine: true,
    },
    {
      field: 'subtitle',
      label: '副标题',
      previous: '旧副标题',
      mine: '旧副标题',
      saved: '新副标题',
      keepsMine: false,
    },
    {
      field: 'footer',
      label: '页脚',
      previous: null,
      mine: null,
      saved: '新页脚',
      keepsMine: false,
    },
  ]);
  expect(keepChanges('site.basic', previous, draft, latest)).toEqual({
    site_name: '本地改名',
    subtitle: '新副标题',
    footer: '新页脚',
  });
});

it('treats banner order as one edit and preserves the exact uploaded URL', () => {
  const previous = editableValue('home.banners', {
    items: [{ image_url: '/api/uploads/site/old.png' }],
  });
  const draft = editableValue('home.banners', {
    items: [
      { image_url: '/api/uploads/site/new-upload.png', title: '上传图' },
      { image_url: '/api/uploads/site/old.png' },
    ],
  });
  const latest = editableValue('home.banners', {
    items: [{ image_url: '/api/uploads/site/another.png' }],
  });
  expect(keepChanges('home.banners', previous, draft, latest)).toEqual(draft);
  expect(validationMessage(draft)).toBeUndefined();
});

it('keeps exact false flags and distinguishes an allowed omission from invalid persisted values', () => {
  expect(storedIssues('auth.policy', { allow_register: false })).toEqual([]);
  expect(
    storedIssues('auth.policy', { allow_register: false, require_student_no: 'wrong' }),
  ).toEqual(['require_student_no 应为布尔值。']);
  expect(storedIssues('site.features', { allow_avatar_upload: null, other: true })).toEqual([
    '未知字段 other。',
    'allow_avatar_upload 应为布尔值。',
  ]);
  expect(
    editableValue('auth.policy', { allow_register: false, require_student_no: 'wrong' }),
  ).toEqual({
    allow_register: false,
    require_student_no: false,
    allow_legacy_login: false,
  });
  expect(editableValue('site.features', { allow_issue_feedback: false })).toMatchObject({
    allow_issue_feedback: false,
    allow_submission: true,
  });
  expect(
    validationMessage(
      editableValue('home.banners', { items: [{ image_url: 'data:image/svg+xml,a' }] }),
    ),
  ).toContain('第 1 张');
});

it('recognizes malformed root, banner items and nested fields without mutating the source', () => {
  expect(storedIssues('auth.policy', null)).toEqual(['配置值应为对象。']);
  const malformed = { items: 'legacy string', old: false };
  expect(storedIssues('home.banners', malformed)).toEqual(['未知字段 old。', 'items 应为列表。']);
  expect(malformed).toEqual({ items: 'legacy string', old: false });
  expect(
    storedIssues('home.banners', {
      items: [false, { image_url: '/api/uploads/site/banner.png', title: true }],
    }),
  ).toEqual(['items[0] 应为对象。', 'items[1].title 应为空值或文本。']);
});

it('rebases legacy login independently and rejects a malformed saved toggle', () => {
  const saved = editableValue('auth.policy', { allow_legacy_login: false });
  const enabled = editableValue('auth.policy', { allow_legacy_login: true });
  const latest = editableValue('auth.policy', { allow_register: false, require_student_no: true });
  expect(keepChanges('auth.policy', saved, enabled, latest)).toEqual({
    allow_register: false,
    require_student_no: true,
    allow_legacy_login: true,
  });
  expect(storedIssues('auth.policy', { allow_legacy_login: 'true' })).toEqual([
    'allow_legacy_login 应为布尔值。',
  ]);
});

it('accepts site.basic.footer up to 512 Unicode code points (including non-BMP) and rejects 513 or NUL', () => {
  const linkFooter = `Powered by [Rhenium](https://github.com/ThackerayEnoch/Rhenium) ${'a'.repeat(448)}`;
  expect([...linkFooter].length).toBe(512);
  expect(storedIssues('site.basic', { site_name: 'OJ', footer: linkFooter })).toEqual([]);
  expect(storedIssues('site.basic', { site_name: 'OJ', footer: `${linkFooter}x` })).toEqual([
    'footer 应为空值或不超过 512 个字符的文本。',
  ]);
  expect(storedIssues('site.basic', { site_name: 'OJ', footer: 'bad\0footer' })).toEqual([
    'footer 应为空值或不超过 512 个字符的文本。',
  ]);
  const nonBmp512 = '🎉'.repeat(512);
  expect(nonBmp512.length).toBe(1024);
  expect([...nonBmp512].length).toBe(512);
  expect(storedIssues('site.basic', { site_name: 'OJ', footer: nonBmp512 })).toEqual([]);
  expect(
    validationMessage(editableValue('site.basic', { site_name: 'OJ', footer: nonBmp512 })),
  ).toBeUndefined();
  expect(
    validationMessage(editableValue('site.basic', { site_name: 'OJ', footer: `${nonBmp512}🎉` })),
  ).toBe('footer 应为空值或不超过 512 个字符的文本。');
});
