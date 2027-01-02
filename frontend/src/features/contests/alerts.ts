import {
  computed,
  inject,
  onScopeDispose,
  ref,
  shallowRef,
  toRaw,
  watch,
  type InjectionKey,
  type Ref,
} from 'vue';
import { useRouter, type Router } from 'vue-router';
import { useToast } from 'primevue/usetoast';
import type { ToastMessageOptions } from 'primevue/toast';
import { useApiClient, type ApiClient } from '@/api/client';
import { useAuthSession } from '@/features/auth/injection';
import type { AuthSessionStore } from '@/features/auth/session';
import { contestAlertToastGroup, useToastGroup } from '@/shared/notify';
import {
  getAnnouncements,
  listClarifications,
  type ClarificationThread,
  type Contest,
  type ContestAnnouncement,
} from './api';
import {
  buildAnnouncementToast,
  buildClarificationToast,
  contestAlertStorageKey,
  createAlertStorageAdapter,
  createToastSlotManager,
  getContestRouteId,
  isTerminalAlertError,
  mapsDiffer,
  reconcileAnnouncementStorage,
  reconcileClarificationStorage,
  type ContestAlertLockRunner,
  type ContestAlertStorage,
  type ContestAlertToastData,
  type ContestAlertToastKind,
} from './alertState';

export {
  contestAlertStorageKey,
  type ContestAlertLockRunner,
  type ContestAlertStorage,
  type ContestAlertToastData,
  type ContestAlertToastKind,
};

export const CONTEST_ALERT_POLL_MS = 30_000;
export const CONTEST_ALERT_FOREGROUND_MIN_GAP_MS = 3_000;
const MAX_STALE_RETRY_BURST = 3;

export interface ContestAlertSource {
  contest: () => Contest | undefined;
  openContent: () => boolean;
  offerJoin?: () => boolean;
  viewingAnnouncements: () => boolean;
  activeClarificationThreadId: () => number | undefined;
}

export interface ContestAlertsControllerOptions {
  auth: AuthSessionStore;
  client: ApiClient;
  router: Router;
  toast: ReturnType<typeof useToast>;
  toastGroup?: string;
  requestLock?: ContestAlertLockRunner;
  isHidden?: () => boolean;
}

export interface ContestAlertsController {
  readonly toastGroup: string;
  readonly unreadAnnouncements: Readonly<Ref<number>>;
  readonly unreadClarifications: Readonly<Ref<number>>;
  bindSource: (source: ContestAlertSource) => () => void;
  syncAnnouncements: (
    contestId: number,
    rows: ContestAnnouncement[],
    options?: { viewingPage?: boolean },
  ) => Promise<void>;
  notifyClarificationActivity: () => Promise<void>;
  refreshClarifications: () => Promise<void>;
  handleToastClose: (message: ToastMessageOptions | undefined) => void;
  openAlertTarget: (message: ToastMessageOptions | undefined) => void;
  dispose: () => void;
}

export const contestAlertsKey: InjectionKey<ContestAlertsController> =
  Symbol('rhenium-contest-alerts');

interface EligibleContext {
  userId: number;
  contestId: number;
  canManage: boolean;
  canPollAnnouncements: boolean;
  canPollClarifications: boolean;
  viewingAnnouncements: boolean;
  activeThreadId: number | undefined;
}

interface BoundContestAlertSource {
  token: symbol;
  source: ContestAlertSource;
}

export function createContestAlertsController(
  options: ContestAlertsControllerOptions,
): ContestAlertsController {
  const { auth, client, router, toast } = options;
  const alertToastGroup = contestAlertToastGroup(options.toastGroup);
  const storage = createAlertStorageAdapter(options.requestLock);
  const toasts = createToastSlotManager(toast);
  const isHidden =
    options.isHidden ??
    (() => typeof document !== 'undefined' && document.visibilityState === 'hidden');
  const unreadAnnouncements = ref(0);
  const unreadClarifications = ref(0);
  const boundSource = shallowRef<BoundContestAlertSource>();

  let disposed = false;
  let epoch = 0;
  let announcementSeq = 0;
  let clarificationSeq = 0;
  let activeScopeKey = '';
  let cachedAnnouncements: ContestAnnouncement[] = [];
  let trackedUnreadClarificationIds: number[] = [];
  let lastObservedWatermarks: Record<string, string> = {};
  let lastObservedRevision = 0;
  let stoppedAnnouncements = false;
  let stoppedClarifications = false;
  let lastPollAt = 0;
  let announcementsSynced = false;
  let clarificationsSynced = false;
  let pendingForegroundSync = false;
  let staleRetryCount = 0;
  let pollTimer: ReturnType<typeof setTimeout> | undefined;

  const routeContestId = computed(() => getContestRouteId(router.currentRoute.value));
  const isViewingAnnouncements = computed(() => {
    const route = router.currentRoute.value;
    const pageId =
      typeof route.meta.pageId === 'string'
        ? route.meta.pageId
        : typeof route.name === 'string'
          ? route.name
          : undefined;
    return (
      pageId === 'ContestAnnouncements' || boundSource.value?.source.viewingAnnouncements() === true
    );
  });
  const activeUserId = computed(() =>
    auth.state.status === 'authenticated' ? auth.state.user?.id : undefined,
  );

  function currentEligibleContext(): EligibleContext | undefined {
    const userId = activeUserId.value;
    const source = boundSource.value?.source;
    const contest = source?.contest();
    const activeContestId = routeContestId.value;
    if (
      disposed ||
      userId === undefined ||
      !source ||
      !contest ||
      activeContestId === undefined ||
      activeContestId !== contest.id
    ) {
      return undefined;
    }
    const open = source.openContent() && !(source.offerJoin?.() ?? false);
    return {
      userId,
      contestId: contest.id,
      canManage: contest.can_manage === true,
      canPollAnnouncements: open,
      canPollClarifications:
        open && (contest.can_manage === true || contest.is_registered === true),
      viewingAnnouncements: isViewingAnnouncements.value,
      activeThreadId: source.activeClarificationThreadId(),
    };
  }

  function matchesContext(ctx: EligibleContext) {
    const live = currentEligibleContext();
    return (
      !!live &&
      live.userId === ctx.userId &&
      live.contestId === ctx.contestId &&
      live.canManage === ctx.canManage
    );
  }

  function clearPollTimer() {
    if (pollTimer !== undefined) {
      clearTimeout(pollTimer);
      pollTimer = undefined;
    }
  }

  function syncObservedFromStorage() {
    const uid = activeUserId.value;
    const cid = routeContestId.value;
    if (uid !== undefined && cid !== undefined) {
      const stored = storage.read(contestAlertStorageKey(uid, cid));
      lastObservedWatermarks = { ...stored.alertedClarifications };
      lastObservedRevision = stored.clarificationRevision;
    } else {
      lastObservedWatermarks = {};
      lastObservedRevision = 0;
    }
  }

  function resetContext() {
    epoch += 1;
    announcementSeq += 1;
    clarificationSeq += 1;
    activeScopeKey = '';
    clearPollTimer();
    toasts.clearAll();
    unreadAnnouncements.value = 0;
    unreadClarifications.value = 0;
    cachedAnnouncements = [];
    trackedUnreadClarificationIds = [];
    stoppedAnnouncements = false;
    stoppedClarifications = false;
    lastPollAt = 0;
    announcementsSynced = false;
    clarificationsSynced = false;
    pendingForegroundSync = false;
    staleRetryCount = 0;
    syncObservedFromStorage();
  }

  async function commitAnnouncements(
    ctx: EligibleContext,
    capturedEpoch: number,
    reqSeq: number,
    rows: ContestAnnouncement[],
    viewingPage: boolean,
  ) {
    if (disposed || capturedEpoch !== epoch || reqSeq !== announcementSeq) return;
    cachedAnnouncements = rows;
    announcementsSynced = true;
    const storageKey = contestAlertStorageKey(ctx.userId, ctx.contestId);
    if (isHidden()) {
      pendingForegroundSync = true;
      const readSet = new Set(storage.read(storageKey).readAnnouncementIds);
      unreadAnnouncements.value = rows.filter((item) => !readSet.has(item.id)).length;
      return;
    }
    let unseenAfter: ContestAnnouncement[] = [];
    let shouldCreateToast = false;
    let committed = false;
    await storage.withLock(storageKey, () => {
      if (disposed || capturedEpoch !== epoch || reqSeq !== announcementSeq) return;
      if (isHidden()) {
        pendingForegroundSync = true;
        return;
      }
      const result = reconcileAnnouncementStorage(storage.read(storageKey), rows, viewingPage);
      if (result.nextStorage) storage.write(storageKey, result.nextStorage);
      unseenAfter = result.unseen;
      shouldCreateToast = result.claimed;
      unreadAnnouncements.value = unseenAfter.length;
      committed = true;
    });
    if (!committed || disposed || capturedEpoch !== epoch || reqSeq !== announcementSeq) return;
    if (isHidden()) {
      pendingForegroundSync = true;
      return;
    }
    toasts.apply(
      'announcement',
      viewingPage ? undefined : buildAnnouncementToast(alertToastGroup, ctx.contestId, unseenAfter),
      shouldCreateToast,
    );
  }

  async function fetchAndCommitAnnouncements(
    ctx: EligibleContext,
    capturedEpoch: number,
    reqSeq: number,
  ) {
    try {
      const rows = await getAnnouncements(ctx.contestId, client);
      const live = currentEligibleContext();
      if (
        disposed ||
        capturedEpoch !== epoch ||
        reqSeq !== announcementSeq ||
        !matchesContext(ctx) ||
        live?.viewingAnnouncements
      )
        return;
      await commitAnnouncements(ctx, capturedEpoch, reqSeq, rows, false);
    } catch (error) {
      if (
        !disposed &&
        capturedEpoch === epoch &&
        reqSeq === announcementSeq &&
        isTerminalAlertError(error)
      ) {
        stoppedAnnouncements = true;
      }
    }
  }

  async function fetchAndCommitClarifications(
    ctx: EligibleContext,
    capturedEpoch: number,
    reqSeq: number,
    startRevision: number,
  ) {
    try {
      const rows = await listClarifications(ctx.contestId, {}, client);
      if (
        disposed ||
        capturedEpoch !== epoch ||
        reqSeq !== clarificationSeq ||
        !matchesContext(ctx)
      )
        return;
      if (isHidden()) {
        pendingForegroundSync = true;
        return;
      }
      const scopedRows = ctx.canManage
        ? rows.filter((row) => row.contest_id === ctx.contestId)
        : rows.filter((row) => row.contest_id === ctx.contestId && row.user_id === ctx.userId);
      const unreadThreads = scopedRows.filter(
        (row) => (ctx.canManage ? row.admin_unread_count : row.user_unread_count) > 0,
      );
      const totalUnread = unreadThreads.reduce(
        (sum, row) => sum + (ctx.canManage ? row.admin_unread_count : row.user_unread_count),
        0,
      );
      const storageKey = contestAlertStorageKey(ctx.userId, ctx.contestId);
      let isStaleRevision = false;
      let shouldCreateToast = false;
      let committed = false;
      let toastThreads: ClarificationThread[] = [];
      let toastTotal = 0;

      await storage.withLock(storageKey, () => {
        if (
          disposed ||
          capturedEpoch !== epoch ||
          reqSeq !== clarificationSeq ||
          !matchesContext(ctx)
        )
          return;
        if (isHidden()) {
          pendingForegroundSync = true;
          return;
        }
        const fresh = storage.read(storageKey);
        if (fresh.clarificationRevision !== startRevision) {
          isStaleRevision = true;
          return;
        }
        const result = reconcileClarificationStorage(
          fresh,
          ctx.canManage,
          unreadThreads,
          currentEligibleContext()?.activeThreadId,
        );
        const committedStorage = result.nextStorage ?? fresh;
        if (result.nextStorage) storage.write(storageKey, result.nextStorage);
        lastObservedRevision = committedStorage.clarificationRevision;
        lastObservedWatermarks = { ...committedStorage.alertedClarifications };
        unreadClarifications.value = totalUnread;
        trackedUnreadClarificationIds = unreadThreads.map((row) => row.id);
        clarificationsSynced = true;
        staleRetryCount = 0;
        shouldCreateToast = result.claimed;
        toastThreads = result.alertableUnread;
        toastTotal = result.alertableUnread.reduce(
          (sum, row) => sum + (ctx.canManage ? row.admin_unread_count : row.user_unread_count),
          0,
        );
        committed = true;
      });

      if (
        disposed ||
        capturedEpoch !== epoch ||
        reqSeq !== clarificationSeq ||
        !matchesContext(ctx)
      )
        return;
      if (isHidden()) {
        pendingForegroundSync = true;
        return;
      }
      if (isStaleRevision) {
        if (staleRetryCount < MAX_STALE_RETRY_BURST) {
          staleRetryCount += 1;
          void refreshClarifications();
        }
        return;
      }
      if (!committed) return;
      toasts.apply(
        'clarification',
        totalUnread === 0
          ? undefined
          : buildClarificationToast(
              alertToastGroup,
              ctx.contestId,
              ctx.canManage,
              toastThreads,
              toastTotal,
            ),
        shouldCreateToast,
      );
    } catch (error) {
      if (
        !disposed &&
        capturedEpoch === epoch &&
        reqSeq === clarificationSeq &&
        isTerminalAlertError(error)
      ) {
        stoppedClarifications = true;
      }
    }
  }

  function scheduleNextPoll(delayMs = CONTEST_ALERT_POLL_MS) {
    clearPollTimer();
    const ctx = currentEligibleContext();
    if (!ctx || isHidden()) return;
    const needAnn = ctx.canPollAnnouncements && !ctx.viewingAnnouncements && !stoppedAnnouncements;
    const needClar = ctx.canPollClarifications && !stoppedClarifications;
    if (needAnn || needClar) pollTimer = setTimeout(() => void pollOnce(), Math.max(0, delayMs));
  }

  async function pollOnce() {
    clearPollTimer();
    const ctx = currentEligibleContext();
    if (!ctx || isHidden()) return;
    const capturedEpoch = epoch;
    const tasks: Promise<void>[] = [];
    if (ctx.canPollAnnouncements && !ctx.viewingAnnouncements && !stoppedAnnouncements) {
      tasks.push(fetchAndCommitAnnouncements(ctx, capturedEpoch, ++announcementSeq));
    }
    if (ctx.canPollClarifications && !stoppedClarifications) {
      const startRevision = storage.read(
        contestAlertStorageKey(ctx.userId, ctx.contestId),
      ).clarificationRevision;
      tasks.push(
        fetchAndCommitClarifications(ctx, capturedEpoch, ++clarificationSeq, startRevision),
      );
    }
    if (tasks.length === 0) return;
    pendingForegroundSync = false;
    lastPollAt = Date.now();
    await Promise.all(tasks);
    if (!disposed && capturedEpoch === epoch) scheduleNextPoll(CONTEST_ALERT_POLL_MS);
  }

  async function refreshClarifications() {
    const ctx = currentEligibleContext();
    if (!ctx || !ctx.canPollClarifications || stoppedClarifications) return;
    if (isHidden()) {
      pendingForegroundSync = true;
      return;
    }
    const startRevision = storage.read(
      contestAlertStorageKey(ctx.userId, ctx.contestId),
    ).clarificationRevision;
    await fetchAndCommitClarifications(ctx, epoch, ++clarificationSeq, startRevision);
  }

  async function notifyClarificationActivity() {
    const ctx = currentEligibleContext();
    if (!ctx || !ctx.canPollClarifications || stoppedClarifications) return;
    const capturedEpoch = epoch;
    const reqSeq = ++clarificationSeq;
    staleRetryCount = 0;
    const storageKey = contestAlertStorageKey(ctx.userId, ctx.contestId);
    let bumpedRevision = 0;
    await storage.withLock(storageKey, () => {
      if (disposed || capturedEpoch !== epoch || reqSeq !== clarificationSeq) return;
      const fresh = storage.read(storageKey);
      bumpedRevision = fresh.clarificationRevision + 1;
      storage.write(storageKey, { ...fresh, clarificationRevision: bumpedRevision });
      lastObservedRevision = bumpedRevision;
      lastObservedWatermarks = { ...fresh.alertedClarifications };
    });
    if (disposed || capturedEpoch !== epoch || reqSeq !== clarificationSeq) return;
    if (isHidden()) {
      pendingForegroundSync = true;
      return;
    }
    await fetchAndCommitClarifications(ctx, capturedEpoch, reqSeq, bumpedRevision);
  }

  async function syncAnnouncements(
    contestId: number,
    rows: ContestAnnouncement[],
    syncOptions: { viewingPage?: boolean } = {},
  ) {
    const ctx = currentEligibleContext();
    if (!ctx || ctx.contestId !== contestId) return;
    await commitAnnouncements(
      ctx,
      epoch,
      ++announcementSeq,
      rows,
      syncOptions.viewingPage ?? ctx.viewingAnnouncements,
    );
  }

  function handleVisibilityChange() {
    if (disposed) return;
    if (isHidden()) return clearPollTimer();
    const ctx = currentEligibleContext();
    if (!ctx) return;
    const elapsed = lastPollAt > 0 ? Date.now() - lastPollAt : Infinity;
    if (pendingForegroundSync || elapsed >= CONTEST_ALERT_FOREGROUND_MIN_GAP_MS) void pollOnce();
    else scheduleNextPoll(CONTEST_ALERT_POLL_MS - elapsed);
  }

  function handleStorageEvent(event: StorageEvent) {
    if (disposed) return;
    const ctx = currentEligibleContext();
    if (!ctx) return;
    const key = contestAlertStorageKey(ctx.userId, ctx.contestId);
    if (event.key !== null && event.key !== key) return;
    const fresh = storage.read(key);
    const readSet = new Set(fresh.readAnnouncementIds);
    const unseen = cachedAnnouncements.filter((item) => !readSet.has(item.id));
    unreadAnnouncements.value = unseen.length;
    toasts.apply(
      'announcement',
      buildAnnouncementToast(alertToastGroup, ctx.contestId, unseen),
      false,
    );

    const clarificationChanged =
      fresh.clarificationRevision !== lastObservedRevision ||
      trackedUnreadClarificationIds.some(
        (id) => !Object.hasOwn(fresh.alertedClarifications, String(id)),
      ) ||
      mapsDiffer(lastObservedWatermarks, fresh.alertedClarifications);
    if (clarificationChanged) {
      lastObservedRevision = fresh.clarificationRevision;
      lastObservedWatermarks = { ...fresh.alertedClarifications };
      if (ctx.canPollClarifications && !stoppedClarifications) {
        if (isHidden()) pendingForegroundSync = true;
        else {
          staleRetryCount = 0;
          void refreshClarifications();
        }
      }
    }
  }

  function openAlertTarget(message: ToastMessageOptions | undefined) {
    if (!message) return;
    const raw = toRaw(message);
    const data = raw.data as ContestAlertToastData | undefined;
    toasts.dismissMessage(raw);
    if (data?.target) void router.push(data.target);
  }

  const stopRouteAuthWatch = watch([routeContestId, activeUserId], resetContext, { flush: 'sync' });
  const stopViewingAnnWatch = watch(
    isViewingAnnouncements,
    (viewing) => {
      if (viewing) announcementSeq += 1;
    },
    { flush: 'sync' },
  );
  const eligibilitySignature = computed(() => {
    const ctx = currentEligibleContext();
    if (!ctx) return '';
    return `${ctx.userId}:${ctx.contestId}:${ctx.canManage ? 1 : 0}:${ctx.canPollAnnouncements ? 1 : 0}:${ctx.canPollClarifications ? 1 : 0}:${ctx.viewingAnnouncements ? 1 : 0}`;
  });
  const stopEligibilityWatch = watch(
    eligibilitySignature,
    (nextSig) => {
      if (!nextSig) return clearPollTimer();
      const ctx = currentEligibleContext();
      if (!ctx) return;
      const nextScopeKey = `${ctx.userId}:${ctx.contestId}:${ctx.canManage ? 1 : 0}`;
      if (activeScopeKey && activeScopeKey !== nextScopeKey) {
        resetContext();
      }
      activeScopeKey = nextScopeKey;
      const needInitialAnn =
        ctx.canPollAnnouncements &&
        !ctx.viewingAnnouncements &&
        !stoppedAnnouncements &&
        !announcementsSynced;
      const needInitialClar =
        ctx.canPollClarifications && !stoppedClarifications && !clarificationsSynced;
      if (isHidden()) {
        if (needInitialAnn || needInitialClar) pendingForegroundSync = true;
        return;
      }
      if (needInitialAnn || needInitialClar || lastPollAt === 0) void pollOnce();
      else {
        const elapsed = Date.now() - lastPollAt;
        if (elapsed >= CONTEST_ALERT_POLL_MS) void pollOnce();
        else scheduleNextPoll(CONTEST_ALERT_POLL_MS - elapsed);
      }
    },
    { immediate: true },
  );

  syncObservedFromStorage();
  if (typeof document !== 'undefined')
    document.addEventListener('visibilitychange', handleVisibilityChange);
  if (typeof window !== 'undefined') window.addEventListener('storage', handleStorageEvent);

  function bindSource(source: ContestAlertSource) {
    const token = Symbol('contest-alert-source');
    boundSource.value = { token, source };
    return () => {
      if (boundSource.value?.token === token) {
        boundSource.value = undefined;
        clearPollTimer();
      }
    };
  }

  function dispose() {
    if (disposed) return;
    disposed = true;
    stopRouteAuthWatch();
    stopViewingAnnWatch();
    stopEligibilityWatch();
    resetContext();
    boundSource.value = undefined;
    if (typeof document !== 'undefined')
      document.removeEventListener('visibilitychange', handleVisibilityChange);
    if (typeof window !== 'undefined') window.removeEventListener('storage', handleStorageEvent);
  }

  return {
    toastGroup: alertToastGroup,
    unreadAnnouncements,
    unreadClarifications,
    bindSource,
    syncAnnouncements,
    notifyClarificationActivity,
    refreshClarifications,
    handleToastClose: toasts.handleClose,
    openAlertTarget,
    dispose,
  };
}

export function useContestAlerts(source: ContestAlertSource) {
  const injected = inject(contestAlertsKey, undefined);
  if (injected) {
    const unbind = injected.bindSource(source);
    onScopeDispose(unbind);
    return injected;
  }
  const local = createContestAlertsController({
    auth: useAuthSession(),
    client: useApiClient(),
    router: useRouter(),
    toast: useToast(),
    toastGroup: useToastGroup(),
  });
  const unbind = local.bindSource(source);
  onScopeDispose(() => {
    unbind();
    local.dispose();
  });
  return local;
}
