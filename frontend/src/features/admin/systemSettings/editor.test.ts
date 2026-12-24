import { apiClient } from '@/api/client';
import { afterEach, beforeEach, expect, it, vi } from 'vite-plus/test';
import { createApp, h, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import { ApiError } from '@/api/errors';
import { authSessionKey } from '@/features/auth/injection';
import { createAuthSession, type AuthApi } from '@/features/auth/session';
import { useSettingsEditor } from './editor';
import type { ConfigRow } from './api';
import type { SettingsKey } from './groups';

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((success, failure) => {
    resolve = success;
    reject = failure;
  });
  return { promise, resolve, reject };
}

const mocks = vi.hoisted(() => ({
  list: vi.fn<() => Promise<ConfigRow[]>>(),
  save: vi.fn(),
  upload: vi.fn<(file: File) => Promise<string>>(),
  success: vi.fn(),
  error: vi.fn(),
  warn: vi.fn(),
}));
vi.mock('./api', () => ({
  listSettings: mocks.list,
  saveSetting: mocks.save,
  uploadBanner: mocks.upload,
}));
vi.mock('@/shared/notify', () => ({ useNotify: () => mocks }));
vi.mock('@/features/policy/queries', () => ({ refreshSavedPolicy: vi.fn() }));
vi.mock('@/features/site/sitePresentation', () => ({ refreshSitePresentation: vi.fn() }));

const site = 'site.basic';
const banners = 'home.banners';
const currentBanner = { image_url: '/api/uploads/site/fixture.png' };
const newBanner = { ...currentBanner, title: '未保存的 Banner 标题' };

function row(key: SettingsKey, value: unknown, revision: string): ConfigRow {
  return { key, value: value as ConfigRow['value'], revision, is_public: true, updated_at: '' };
}

let app: App | undefined;
beforeEach(() => {
  vi.resetAllMocks();
  mocks.list.mockResolvedValue([
    row(site, { site_name: '原站点' }, '101'),
    row(banners, { items: [currentBanner] }, '202'),
  ]);
});
afterEach(() => {
  app?.unmount();
  app = undefined;
});

async function mount(perms = ['system_config:view', 'system_config:update']) {
  const api: AuthApi = {
    getCurrentUser: vi.fn(async () => {
      throw new Error('Keep the login summary');
    }),
    login: vi.fn(async () => ({
      id: 1,
      username: 'editor',
      nickname: 'Editor',
      password_initialized: true,
      roles: [],
      perms,
    })),
    register: vi.fn(),
    logout: vi.fn(),
    firstPassword: vi.fn(),
    changePassword: vi.fn(),
  };
  const auth = createAuthSession(api);
  await auth.login({ username: 'editor', password: 'fixture' });
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/', component: { render: () => h('div') } }],
  });
  await router.push('/');
  let editor: ReturnType<typeof useSettingsEditor> | undefined;
  app = createApp({
    setup() {
      editor = useSettingsEditor();
      return () => h('div');
    },
  });
  app.provide(authSessionKey, auth).use(router).mount(document.createElement('div'));
  if (!editor) throw new Error('Settings editor failed to initialize');
  return { auth, editor };
}

it('allows a viewer to read and denies writes, and never loads for a write-only actor', async () => {
  const viewer = (await mount(['system_config:view'])).editor;
  await vi.waitFor(() => expect(viewer.groups[site]).toBeDefined());
  viewer.updateDraft(site, { site_name: '修改' });
  await viewer.save(site);
  await viewer.upload(banners, new File([], 'image.png'), 0);
  expect(viewer.groups[site]?.draft).toMatchObject({ site_name: '原站点' });
  expect(mocks.save).not.toHaveBeenCalled();
  expect(mocks.upload).not.toHaveBeenCalled();

  app?.unmount();
  const writer = (await mount(['system_config:update'])).editor;
  expect(writer.denied.value).toBe(true);
  expect(writer.canView.value).toBe(false);
  expect(writer.canEdit.value).toBe(false);
  expect(writer.groups).toEqual({});
  expect(mocks.list).toHaveBeenCalledOnce();
});

it('saves only its group and keeps a sibling draft and revision across a reload', async () => {
  const { editor } = await mount();
  await vi.waitFor(() => expect(editor.groups[banners]).toBeDefined());
  editor.updateDraft(banners, { items: [newBanner] });
  editor.updateDraft(site, { site_name: '新站点' });
  mocks.save.mockResolvedValue({ kind: 'row', row: row(site, { site_name: '新站点' }, '102') });

  await editor.save(site);
  await editor.load();

  expect(mocks.save).toHaveBeenCalledWith(site, { site_name: '新站点' }, '101', apiClient);
  expect(editor.groups[site]?.row.revision).toBe('102');
  expect(editor.groups[banners]?.row.revision).toBe('202');
  expect(editor.groups[banners]?.draft).toEqual({ items: [newBanner] });
});

it.each(['forbidden', 'receipt'] as const)(
  'invalidates an in-flight sibling upload when a save returns %s',
  async (outcome) => {
    const { editor } = await mount();
    await vi.waitFor(() => expect(editor.groups[banners]).toBeDefined());
    const pending = deferred<string>();
    mocks.upload.mockReturnValueOnce(pending.promise);
    if (outcome === 'receipt') mocks.save.mockResolvedValueOnce({ kind: 'receipt', key: site });
    else mocks.save.mockRejectedValueOnce(new ApiError(403, 'PERM_FORBIDDEN'));

    const upload = editor.upload(banners, new File([], 'banner.png'), 0);
    expect(editor.busyGroups[banners]).toBe(true);
    expect(editor.busyGroups[site]).toBe(false);
    await editor.save(site);
    expect(editor.denied.value).toBe(true);
    expect(editor.groups).toEqual({});
    expect(Object.values(editor.busyGroups)).toEqual([false, false, false, false]);
    pending.resolve('/api/uploads/site/late.png');
    await upload;

    expect(editor.groups).toEqual({});
    if (outcome === 'receipt') {
      const message = '保存已确认。当前权限无法读取配置详情。';
      expect(editor.readError.value).toBe(message);
      expect(mocks.success.mock.calls).toEqual([[message]]);
      expect(mocks.error).not.toHaveBeenCalled();
    } else {
      expect(mocks.error).toHaveBeenCalledOnce();
      expect(mocks.success).not.toHaveBeenCalled();
    }
  },
);

it('clears a private draft and ignores a previous actor’s read after view permission is lost', async () => {
  const { editor, auth } = await mount();
  await vi.waitFor(() => expect(editor.groups[site]).toBeDefined());
  editor.updateDraft(site, { site_name: '私有草稿' });
  const oldRead = deferred<ConfigRow[]>();
  mocks.list.mockReturnValueOnce(oldRead.promise);
  const reload = editor.load();
  if (!auth.state.user) throw new Error('Missing actor');
  auth.state.user.perms = ['system_config:update'];

  expect(editor.denied.value).toBe(true);
  expect(editor.groups).toEqual({});
  oldRead.resolve([row(site, { site_name: '迟到的设置' }, '102')]);
  await reload;

  expect(editor.groups).toEqual({});
  expect(editor.loading.value).toBe(false);
});

it('retains the draft after a failed conflict reread and writes only after explicit confirmation', async () => {
  const { editor } = await mount();
  await vi.waitFor(() => expect(editor.groups[site]).toBeDefined());
  editor.updateDraft(site, { site_name: '草稿', subtitle: null, footer: null });
  editor.updateDraft(banners, { items: [newBanner] });
  mocks.save.mockRejectedValueOnce(new ApiError(409, 'CONFIG_REVISION_CONFLICT'));
  mocks.list.mockRejectedValueOnce(new Error('GET failed'));

  await editor.save(site);
  expect(editor.groups[site]).toMatchObject({
    conflict: true,
    rereadFailed: true,
    draft: { site_name: '草稿' },
  });
  await editor.save(site, 'conflict');
  expect(mocks.save).toHaveBeenCalledOnce();

  mocks.list.mockResolvedValueOnce([
    row(site, { site_name: '服务器名称', footer: '服务器页脚' }, '105'),
  ]);
  await editor.reread(site);
  expect(editor.differenceFor(site)).not.toHaveLength(0);
  expect(mocks.save).toHaveBeenCalledOnce();
  mocks.save.mockResolvedValueOnce({
    kind: 'row',
    row: row(site, { site_name: '草稿', footer: '服务器页脚' }, '106'),
  });
  await editor.save(site, 'conflict');
  expect(mocks.save).toHaveBeenLastCalledWith(
    site,
    expect.objectContaining({ site_name: '草稿', footer: '服务器页脚' }),
    '105',
    apiClient,
  );
  expect(editor.groups[banners]?.draft).toEqual({ items: [newBanner] });
});

it('requires explicit repair confirmation with the malformed group’s own revision', async () => {
  mocks.list.mockResolvedValue([
    row(site, { site_name: '现有站点' }, '101'),
    row(banners, { items: '旧版格式' }, '202'),
  ]);
  const { editor } = await mount();
  await vi.waitFor(() => expect(editor.repairFor(banners)?.revision).toBe('202'));
  editor.updateDraft(site, { site_name: '另一个面板的草稿' });

  await editor.save(banners);
  await editor.save(banners, 'repair', '101');
  expect(mocks.save).not.toHaveBeenCalled();

  mocks.save.mockResolvedValue({ kind: 'row', row: row(banners, { items: [] }, '203') });
  await editor.save(banners, 'repair', '202');
  expect(mocks.save).toHaveBeenCalledWith(banners, { items: [] }, '202', apiClient);
  expect(editor.repairFor(banners)).toBeUndefined();
  expect(editor.groups[site]?.draft).toEqual({ site_name: '另一个面板的草稿' });
  expect(editor.groups[site]?.row.revision).toBe('101');
});
