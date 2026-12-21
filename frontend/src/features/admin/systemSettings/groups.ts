import type { PageId } from '@/theme/pages';

export const settingsGroups = [
  { key: 'site.basic', page: 'AdminSiteBasics', title: '站点基础', icon: 'pi pi-globe' },
  { key: 'home.banners', page: 'AdminHomeBanners', title: '首页 Banner', icon: 'pi pi-images' },
  {
    key: 'auth.policy',
    page: 'AdminRegistrationPolicy',
    title: '注册策略',
    icon: 'pi pi-user-plus',
  },
  { key: 'site.features', page: 'AdminFeaturePolicy', title: '功能开关', icon: 'pi pi-sliders-h' },
] as const satisfies readonly { key: string; page: PageId; title: string; icon: string }[];

export type SettingsKey = (typeof settingsGroups)[number]['key'];
