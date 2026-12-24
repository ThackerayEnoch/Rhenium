import type { components } from '@/api/generated/schema';
import { objectValue, safeSiteImage, safeSiteLink } from '@/features/site/presentation';
import type { SettingsKey } from './groups';

type Schemas = components['schemas'];
export type SettingsValue =
  | Schemas['SiteBasic']
  | Schemas['HomeBanners']
  | Schemas['RegistrationPolicy']
  | Schemas['FeaturePolicy'];

export const registrationFlags = [
  { field: 'allow_register', label: '开放注册', defaultValue: true },
  { field: 'require_student_no', label: '注册时必填学号', defaultValue: false },
  { field: 'allow_legacy_login', label: '允许通过旧系统登录', defaultValue: false },
] as const;
export const featureFlags = [
  { field: 'allow_avatar_upload', label: '允许上传头像', defaultValue: true },
  { field: 'allow_profile_update', label: '允许修改个人资料', defaultValue: true },
  { field: 'allow_submission', label: '允许提交评测', defaultValue: true },
  { field: 'allow_issue_feedback', label: '允许问题反馈', defaultValue: true },
] as const;

const siteFields = { site_name: 64, subtitle: 128, footer: 256 } as const;
const bannerFields = ['image_url', 'link_url', 'title'] as const;

function validText(value: unknown, max = Infinity): value is string {
  return typeof value === 'string' && !value.includes('\0') && [...value].length <= max;
}

function validOptionalText(value: unknown, max = Infinity) {
  return value == null || validText(value, max);
}

function unknownFields(fields: Record<string, unknown>, allowed: readonly string[]) {
  return Object.keys(fields).filter((field) => !allowed.includes(field));
}

export function storedIssues(key: SettingsKey, raw: unknown): string[] {
  const fields = objectValue(raw);
  if (!fields) return ['配置值应为对象。'];
  const flags = key === 'auth.policy' ? registrationFlags : featureFlags;
  const allowed =
    key === 'site.basic'
      ? Object.keys(siteFields)
      : key === 'home.banners'
        ? ['items']
        : flags.map(({ field }) => field);
  const issues = unknownFields(fields, allowed).map((field) => `未知字段 ${field}。`);

  switch (key) {
    case 'site.basic':
      if (!validText(fields.site_name, siteFields.site_name) || !fields.site_name.trim()) {
        issues.push('site_name 应为 1–64 个字符且不能仅含空白。');
      }
      for (const field of ['subtitle', 'footer'] as const) {
        if (!validOptionalText(fields[field], siteFields[field])) {
          issues.push(`${field} 应为空值或不超过 ${siteFields[field]} 个字符的文本。`);
        }
      }
      break;
    case 'home.banners': {
      const items: unknown = fields.items;
      if (!Array.isArray(items)) {
        issues.push('items 应为列表。');
        break;
      }
      if (items.length > 20) issues.push('items 不可超过 20 张。');
      items.forEach((item: unknown, index) => {
        const banner = objectValue(item);
        const location = `items[${index}]`;
        if (!banner) {
          issues.push(`${location} 应为对象。`);
          return;
        }
        for (const field of unknownFields(banner, bannerFields)) {
          issues.push(`${location} 含未知字段 ${field}。`);
        }
        if (!validText(banner.image_url, 255) || !safeSiteImage(banner.image_url)) {
          issues.push(`${location}.image_url 不是可用的图片地址。`);
        }
        if (
          !validOptionalText(banner.link_url) ||
          (banner.link_url && !safeSiteLink(banner.link_url))
        ) {
          issues.push(`${location}.link_url 不是可用的跳转地址。`);
        }
        if (!validOptionalText(banner.title)) issues.push(`${location}.title 应为空值或文本。`);
      });
      break;
    }
    case 'auth.policy':
    case 'site.features':
      for (const { field } of flags) {
        if (Object.hasOwn(fields, field) && typeof fields[field] !== 'boolean') {
          issues.push(`${field} 应为布尔值。`);
        }
      }
  }
  return issues;
}

function flag(value: unknown, fallback: boolean): boolean {
  return typeof value === 'boolean' ? value : fallback;
}

function asText(value: unknown): string | null {
  return typeof value === 'string' ? value : null;
}

export function editableValue(key: SettingsKey, raw: unknown): SettingsValue {
  const fields = objectValue(raw);
  switch (key) {
    case 'site.basic':
      return {
        site_name: asText(fields?.site_name) ?? '',
        subtitle: asText(fields?.subtitle),
        footer: asText(fields?.footer),
      };
    case 'home.banners': {
      const items: unknown = fields?.items;
      return {
        items: Array.isArray(items)
          ? items.map((item: unknown) => {
              const row = objectValue(item);
              return {
                image_url: asText(row?.image_url) ?? '',
                link_url: asText(row?.link_url),
                title: asText(row?.title),
              };
            })
          : [],
      };
    }
    case 'auth.policy':
      return {
        allow_register: flag(fields?.allow_register, true),
        require_student_no: flag(fields?.require_student_no, false),
        allow_legacy_login: flag(fields?.allow_legacy_login, false),
      };
    case 'site.features':
      return {
        allow_avatar_upload: flag(fields?.allow_avatar_upload, true),
        allow_profile_update: flag(fields?.allow_profile_update, true),
        allow_submission: flag(fields?.allow_submission, true),
        allow_issue_feedback: flag(fields?.allow_issue_feedback, true),
      };
  }
}

export function validationMessage(value: SettingsValue): string | undefined {
  if ('site_name' in value) {
    if (!value.site_name.trim()) return '请输入站点名称。';
    return storedIssues('site.basic', value)[0];
  }
  if ('items' in value) {
    const index = value.items.findIndex(
      (item) => !safeSiteImage(item.image_url) || (!!item.link_url && !safeSiteLink(item.link_url)),
    );
    if (index >= 0) return `请检查第 ${index + 1} 张 Banner 的图片地址及跳转地址。`;
    return storedIssues('home.banners', value)[0];
  }
  return storedIssues('allow_register' in value ? 'auth.policy' : 'site.features', value)[0];
}

const fieldLabels: Record<string, string> = {
  site_name: '站点名称',
  subtitle: '副标题',
  footer: '页脚',
  items: '首页 Banner 顺序与内容',
  ...Object.fromEntries(
    [...registrationFlags, ...featureFlags].map(({ field, label }) => [field, label]),
  ),
};

function same(a: unknown, b: unknown): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

export function compareSettings(
  original: SettingsValue,
  draft: SettingsValue,
  current: SettingsValue,
) {
  const baseline = objectValue(original);
  const local = objectValue(draft);
  const latest = objectValue(current);
  return Object.keys(fieldLabels).flatMap((field) => {
    const previous = baseline?.[field];
    const mine = local?.[field];
    const saved = latest?.[field];
    if (same(previous, mine) && same(previous, saved)) return [];
    return [
      { field, label: fieldLabels[field], previous, mine, saved, keepsMine: !same(mine, previous) },
    ];
  });
}

export function keepChanges(
  key: SettingsKey,
  original: SettingsValue,
  draft: SettingsValue,
  current: SettingsValue,
) {
  const merged = { ...current };
  for (const change of compareSettings(original, draft, current)) {
    if (change.keepsMine) Object.assign(merged, { [change.field]: change.mine });
  }
  return editableValue(key, merged);
}
