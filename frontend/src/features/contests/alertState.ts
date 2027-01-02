import { toRaw } from 'vue';
import type { RouteLocationRaw } from 'vue-router';
import type { useToast } from 'primevue/usetoast';
import type { ToastMessageOptions } from 'primevue/toast';
import { ApiError, isAuthHandled } from '@/api/errors';
import { positiveId } from '@/features/submissions/progress';
import type { ClarificationThread, ContestAnnouncement } from './api';

const MAX_STORED_ANNOUNCEMENT_IDS = 200;
const CONTEST_PAGE_IDS = new Set([
  'Contest',
  'ContestProblems',
  'ContestProblem',
  'ContestSubmissions',
  'ContestRank',
  'ContestAnnouncements',
  'Clarifications',
  'Clarification',
]);

export type ContestAlertToastKind = 'contest-announcement' | 'contest-clarification';

export interface ContestAlertToastData {
  kind: ContestAlertToastKind;
  contestId: number;
  actionLabel: string;
  target: RouteLocationRaw;
  targetKey: string;
  instanceId?: number;
}

export interface ContestAlertStorage {
  readAnnouncementIds: number[];
  alertedAnnouncementIds: number[];
  alertedClarifications: Record<string, string>;
  clarificationRevision: number;
}

export type ContestAlertLockRunner = <T>(name: string, task: () => T | Promise<T>) => Promise<T>;

export function contestAlertStorageKey(userId: number, contestId: number) {
  return `rhenium:contest-alerts:v1:u${userId}:c${contestId}`;
}

export function getContestRouteId(route: {
  meta: Record<string, unknown>;
  name?: unknown;
  params: Record<string, unknown>;
}) {
  const pageId =
    typeof route.meta.pageId === 'string'
      ? route.meta.pageId
      : typeof route.name === 'string'
        ? route.name
        : undefined;
  return pageId && CONTEST_PAGE_IDS.has(pageId) ? positiveId(route.params.contestId) : undefined;
}

export function isTerminalAlertError(error: unknown) {
  return (
    isAuthHandled(error) || (error instanceof ApiError && [401, 403, 404].includes(error.status))
  );
}

export function createToastSlotManager(toast: ReturnType<typeof useToast>) {
  let nextInstanceId = 0;
  const slots = {
    announcement: {
      msg: undefined as ToastMessageOptions | undefined,
      key: '',
      instanceId: 0,
    },
    clarification: {
      msg: undefined as ToastMessageOptions | undefined,
      key: '',
      instanceId: 0,
    },
  };

  function messageInstanceId(message: ToastMessageOptions | undefined) {
    const raw = message ? toRaw(message) : undefined;
    const data = raw?.data as { instanceId?: unknown } | undefined;
    return typeof data?.instanceId === 'number' ? data.instanceId : undefined;
  }

  function matchesEntry(
    entry: { msg: ToastMessageOptions | undefined; instanceId: number },
    message: ToastMessageOptions,
  ) {
    if (!entry.msg) return false;
    const msgId = messageInstanceId(message);
    if (msgId !== undefined && entry.instanceId > 0) return msgId === entry.instanceId;
    return toRaw(message) === toRaw(entry.msg);
  }

  function remove(slot: 'announcement' | 'clarification') {
    const entry = slots[slot];
    if (!entry.msg) return;
    const current = entry.msg;
    entry.msg = undefined;
    entry.key = '';
    entry.instanceId = 0;
    toast.remove(current);
  }

  function apply(
    slot: 'announcement' | 'clarification',
    built: { message: ToastMessageOptions; targetKey: string } | undefined,
    allowCreate: boolean,
  ) {
    if (!built) return remove(slot);
    const entry = slots[slot];
    if (!allowCreate && !entry.msg) return;
    if (entry.msg && entry.key === built.targetKey) return;
    remove(slot);
    const instanceId = ++nextInstanceId;
    const data = built.message.data as ContestAlertToastData | undefined;
    const message: ToastMessageOptions = data
      ? { ...built.message, data: { ...data, instanceId } }
      : { ...built.message };
    entry.msg = message;
    entry.key = built.targetKey;
    entry.instanceId = instanceId;
    toast.add(message);
  }

  function handleClose(message: ToastMessageOptions | undefined) {
    if (!message) return;
    if (matchesEntry(slots.announcement, message)) {
      slots.announcement.msg = undefined;
      slots.announcement.key = '';
      slots.announcement.instanceId = 0;
    }
    if (matchesEntry(slots.clarification, message)) {
      slots.clarification.msg = undefined;
      slots.clarification.key = '';
      slots.clarification.instanceId = 0;
    }
  }

  function dismissMessage(message: ToastMessageOptions) {
    if (matchesEntry(slots.announcement, message)) remove('announcement');
    else if (matchesEntry(slots.clarification, message)) remove('clarification');
    else toast.remove(toRaw(message));
  }

  function clearAll() {
    remove('announcement');
    remove('clarification');
  }

  return { remove, apply, handleClose, dismissMessage, clearAll };
}

export function emptyAlertStorage(): ContestAlertStorage {
  return {
    readAnnouncementIds: [],
    alertedAnnouncementIds: [],
    alertedClarifications: {},
    clarificationRevision: 0,
  };
}

function cloneStorage(value: ContestAlertStorage): ContestAlertStorage {
  return {
    readAnnouncementIds: [...value.readAnnouncementIds],
    alertedAnnouncementIds: [...value.alertedAnnouncementIds],
    alertedClarifications: { ...value.alertedClarifications },
    clarificationRevision: value.clarificationRevision,
  };
}

function parsePositiveIds(value: unknown): number[] {
  if (!Array.isArray(value)) return [];
  return [
    ...new Set(
      value.filter(
        (item): item is number =>
          typeof item === 'number' && Number.isSafeInteger(item) && item > 0,
      ),
    ),
  ];
}

function parseWatermarks(value: unknown): Record<string, string> {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return {};
  const result: Record<string, string> = {};
  for (const [key, entry] of Object.entries(value as Record<string, unknown>)) {
    if (typeof entry === 'string') result[key] = entry;
  }
  return result;
}

export function parseAlertStorage(raw: string | null): ContestAlertStorage {
  if (!raw) return emptyAlertStorage();
  try {
    const parsed = JSON.parse(raw) as Partial<Record<keyof ContestAlertStorage, unknown>>;
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return emptyAlertStorage();
    const rev = parsed.clarificationRevision;
    return {
      readAnnouncementIds: parsePositiveIds(parsed.readAnnouncementIds),
      alertedAnnouncementIds: parsePositiveIds(parsed.alertedAnnouncementIds),
      alertedClarifications: parseWatermarks(parsed.alertedClarifications),
      clarificationRevision:
        typeof rev === 'number' && Number.isSafeInteger(rev) && rev >= 0 ? rev : 0,
    };
  } catch {
    return emptyAlertStorage();
  }
}

export function createAlertStorageAdapter(customLockRunner?: ContestAlertLockRunner) {
  const memoryFallback = new Map<string, ContestAlertStorage>();
  const memoryPinnedKeys = new Set<string>();
  const inTabLocks = new Map<string, Promise<unknown>>();

  function read(key: string): ContestAlertStorage {
    if (memoryPinnedKeys.has(key)) {
      const saved = memoryFallback.get(key);
      return saved ? cloneStorage(saved) : emptyAlertStorage();
    }
    try {
      if (typeof window !== 'undefined' && window.localStorage) {
        return parseAlertStorage(window.localStorage.getItem(key));
      }
    } catch {
      // Fall back to in-memory storage when browser storage is inaccessible.
    }
    const saved = memoryFallback.get(key);
    return saved ? cloneStorage(saved) : emptyAlertStorage();
  }

  function write(key: string, value: ContestAlertStorage) {
    const copy = cloneStorage(value);
    if (memoryPinnedKeys.has(key)) {
      memoryFallback.set(key, copy);
      return;
    }
    try {
      if (typeof window !== 'undefined' && window.localStorage) {
        window.localStorage.setItem(key, JSON.stringify(copy));
        return;
      }
    } catch {
      // Pin this key to in-memory storage once writes fail so older readable
      // localStorage values cannot overwrite newer in-memory state.
      memoryPinnedKeys.add(key);
    }
    memoryFallback.set(key, copy);
  }

  function runInTabLock<T>(key: string, task: () => T | Promise<T>): Promise<T> {
    const previous = inTabLocks.get(key) ?? Promise.resolve();
    const run = previous.then(task, task);
    const cleanup = run.then(
      () => undefined,
      () => undefined,
    );
    inTabLocks.set(key, cleanup);
    void cleanup.finally(() => {
      if (inTabLocks.get(key) === cleanup) inTabLocks.delete(key);
    });
    return run;
  }

  async function withLock<T>(key: string, task: () => T | Promise<T>): Promise<T> {
    if (customLockRunner) return customLockRunner(key, task);
    const webLocks = typeof navigator !== 'undefined' ? navigator.locks : undefined;
    if (webLocks && typeof webLocks.request === 'function') {
      let started = false;
      try {
        return await webLocks.request(key, async () => {
          started = true;
          return await task();
        });
      } catch (error) {
        if (started) throw error;
      }
    }
    return runInTabLock(key, task);
  }

  return { read, write, withLock };
}

export function pruneAnnouncementIds(
  existing: number[],
  additions: number[],
  activeServerIds: number[],
) {
  const merged = Array.from(new Set([...existing, ...additions]));
  if (merged.length <= MAX_STORED_ANNOUNCEMENT_IDS) return merged;
  const activeSet = new Set(activeServerIds);
  const keptActive = merged.filter((id) => activeSet.has(id));
  const keptActiveSet = new Set(keptActive);
  const historical = merged.filter((id) => !keptActiveSet.has(id)).sort((a, b) => b - a);
  return [
    ...keptActive,
    ...historical.slice(0, Math.max(0, MAX_STORED_ANNOUNCEMENT_IDS - keptActive.length)),
  ];
}

function arraysEqual(a: readonly number[], b: readonly number[]) {
  if (a.length !== b.length) return false;
  const setA = new Set(a);
  return b.every((item) => setA.has(item));
}

export function mapsDiffer(a: Record<string, string>, b: Record<string, string>) {
  const keysA = Object.keys(a);
  return keysA.length !== Object.keys(b).length || keysA.some((key) => a[key] !== b[key]);
}

export function clarificationWatermark(canManage: boolean, thread: ClarificationThread) {
  return `${canManage ? 'staff' : 'user'}:${canManage ? thread.admin_unread_count : thread.user_unread_count}:${thread.last_message_at}`;
}

export function reconcileAnnouncementStorage(
  fresh: ContestAlertStorage,
  rows: ContestAnnouncement[],
  viewingPage: boolean,
): {
  nextStorage?: ContestAlertStorage;
  unseen: ContestAnnouncement[];
  claimed: boolean;
} {
  const serverIds = rows.map((item) => item.id);
  const readSet = new Set(fresh.readAnnouncementIds);
  const alertedSet = new Set(fresh.alertedAnnouncementIds);
  if (viewingPage) {
    const nextRead = pruneAnnouncementIds(fresh.readAnnouncementIds, serverIds, serverIds);
    const nextAlerted = pruneAnnouncementIds(fresh.alertedAnnouncementIds, serverIds, serverIds);
    const changed =
      !arraysEqual(fresh.readAnnouncementIds, nextRead) ||
      !arraysEqual(fresh.alertedAnnouncementIds, nextAlerted);
    return {
      nextStorage: changed
        ? { ...fresh, readAnnouncementIds: nextRead, alertedAnnouncementIds: nextAlerted }
        : undefined,
      unseen: [],
      claimed: false,
    };
  }
  const claimedIds = serverIds.filter((id) => !readSet.has(id) && !alertedSet.has(id));
  return {
    nextStorage:
      claimedIds.length > 0
        ? {
            ...fresh,
            alertedAnnouncementIds: pruneAnnouncementIds(
              fresh.alertedAnnouncementIds,
              claimedIds,
              serverIds,
            ),
          }
        : undefined,
    unseen: rows.filter((item) => !readSet.has(item.id)),
    claimed: claimedIds.length > 0,
  };
}

export function reconcileClarificationStorage(
  fresh: ContestAlertStorage,
  canManage: boolean,
  unreadThreads: ClarificationThread[],
  activeThreadId: number | undefined,
): {
  nextStorage?: ContestAlertStorage;
  alertableUnread: ClarificationThread[];
  claimed: boolean;
} {
  const alertableUnread = unreadThreads.filter((row) => row.id !== activeThreadId);
  const unreadIdSet = new Set(unreadThreads.map((row) => String(row.id)));
  const nextAlerted: Record<string, string> = {};
  for (const [id, wm] of Object.entries(fresh.alertedClarifications)) {
    if (unreadIdSet.has(id)) nextAlerted[id] = wm;
  }
  let claimedCount = 0;
  for (const thread of alertableUnread) {
    const key = String(thread.id);
    const wm = clarificationWatermark(canManage, thread);
    if (fresh.alertedClarifications[key] !== wm) claimedCount += 1;
    nextAlerted[key] = wm;
  }
  const changed = mapsDiffer(fresh.alertedClarifications, nextAlerted);
  return {
    nextStorage: changed
      ? {
          ...fresh,
          alertedClarifications: nextAlerted,
          clarificationRevision: fresh.clarificationRevision + 1,
        }
      : undefined,
    alertableUnread,
    claimed: claimedCount > 0,
  };
}

export function buildAnnouncementToast(
  group: string,
  contestId: number,
  unseen: ContestAnnouncement[],
): { message: ToastMessageOptions; targetKey: string } | undefined {
  const latest = unseen[0];
  if (!latest) return undefined;
  const detail =
    unseen.length === 1
      ? `「${latest.title}」已发布，请注意查看。`
      : `最新：「${latest.title}」等 ${unseen.length} 条未读公告，请注意查看。`;
  const targetKey = `ann:${contestId}:${unseen.map((item) => item.id).join(',')}`;
  return {
    targetKey,
    message: {
      group,
      severity: 'warn',
      summary: '新比赛公告',
      detail,
      closable: true,
      data: {
        kind: 'contest-announcement',
        contestId,
        actionLabel: '查看公告',
        target: { name: 'ContestAnnouncements', params: { contestId } },
        targetKey,
      } satisfies ContestAlertToastData,
    },
  };
}

export function buildClarificationToast(
  group: string,
  contestId: number,
  canManage: boolean,
  unreadThreads: ClarificationThread[],
  totalUnread: number,
): { message: ToastMessageOptions; targetKey: string } | undefined {
  if (unreadThreads.length === 0 || totalUnread <= 0) return undefined;
  const single = unreadThreads.length === 1 ? unreadThreads[0] : undefined;
  const summary = canManage ? '收到新的比赛答疑' : '答疑收到管理员回复';
  const detail = single
    ? canManage
      ? `「${single.title}」有 ${single.admin_unread_count} 条未读消息，请及时处理。`
      : `「${single.title}」有 ${single.user_unread_count} 条管理员新回复，请及时查看。`
    : canManage
      ? `当前有 ${unreadThreads.length} 个答疑会话共 ${totalUnread} 条未读消息，请及时处理。`
      : `您有 ${unreadThreads.length} 个答疑会话共 ${totalUnread} 条管理员新回复，请及时查看。`;
  const target: RouteLocationRaw = single
    ? { name: 'Clarification', params: { contestId, threadId: single.id } }
    : { name: 'Clarifications', params: { contestId } };
  const targetKey = `clar:${contestId}:${canManage ? 'staff' : 'user'}:${unreadThreads
    .map((item) => `${item.id}:${canManage ? item.admin_unread_count : item.user_unread_count}`)
    .join(',')}`;
  return {
    targetKey,
    message: {
      group,
      severity: 'warn',
      summary,
      detail,
      closable: true,
      data: {
        kind: 'contest-clarification',
        contestId,
        actionLabel: '查看答疑',
        target,
        targetKey,
      } satisfies ContestAlertToastData,
    },
  };
}
