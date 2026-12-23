import { useNotify } from '@/shared/notify';
import { computed, reactive, ref, watch } from 'vue';
import type { components } from '@/api/generated/schema';
import { ApiError } from '@/api/errors';
import {
  getIpStrategy,
  importIpStrategies,
  listIpStrategies,
  listUsers,
  parseIpImport,
  saveIpStrategy,
  type AdminUser,
  type IpImport,
  type IpStrategyWrite,
  type IpStrategyQuery,
} from './api';
import { useAdminAction, useAdminActor, useAdminQuery } from './requests';

export type IpMode = components['schemas']['IpMode'];
export type IpScope = components['schemas']['IpScope'];

export function splitIpEntries(value: string) {
  return value
    .split(/[\s,，;；]+/)
    .map((ip) => ip.trim())
    .filter(Boolean);
}

export function mergeIpEntries(existing: string[], pending: string): string[] {
  return [...new Set([...existing, ...splitIpEntries(pending)])];
}

export function splitAddresses(values: string[], ipv6: boolean) {
  return values.filter((address) => address.includes(':') === ipv6);
}

function validId(value: string) {
  const id = Number(value.trim());
  return /^\d+$/.test(value.trim()) && Number.isSafeInteger(id) && id > 0 ? id : undefined;
}

export function useIpStrategy(listActive: () => boolean) {
  const { user, permits } = useAdminActor();
  const searchText = ref('');
  const userId = ref<number>();
  const userChoice = ref<AdminUser | string>();
  const selected = ref<Pick<AdminUser, 'username' | 'nickname'>>();
  const page = ref(1);
  const filter = reactive<{ keyword: string; status?: IpStrategyQuery['status'] }>({ keyword: '' });
  const list = useAdminQuery(() =>
    listIpStrategies({
      page: page.value,
      page_size: 10,
      keyword: filter.keyword || undefined,
      status: filter.status,
    }),
  );
  const userSearch = useAdminQuery(() => listUsers(1, 15, searchText.value.trim()));
  const strategy = useAdminQuery(() => {
    if (!listActive() || !userId.value) return Promise.resolve(undefined);
    return getIpStrategy(userId.value);
  });
  const action = useAdminAction();
  const form = reactive<{
    ipv4Mode: IpMode;
    ipv6Mode: IpMode;
    ipScope: IpScope;
    ipv4: string[];
    ipv6: string[];
    enabled: boolean;
    remark?: string | null;
  }>({
    ipv4Mode: 'ALLOW_ALL',
    ipv6Mode: 'ALLOW_ALL',
    ipScope: 'ALL',
    ipv4: [],
    ipv6: [],
    enabled: true,
  });
  const neverExpire = ref(true);
  const expire = ref<Date | null>(null);
  const editing = ref(false);
  const pendingAction = ref<'toggle' | 'reset'>();
  const validation = ref('');
  const feedback = ref('');
  const notify = useNotify();
  let requestGeneration = 0;
  watch(
    [user, listActive, () => permits('whitelist:manage'), () => permits('user:view:all')],
    () => {
      requestGeneration += 1;
      list.clear();
      strategy.clear();
      userSearch.clear();
      userId.value = undefined;
      selected.value = undefined;
      userChoice.value = undefined;
      editing.value = false;
      pendingAction.value = undefined;
      feedback.value = '';
      if (listActive()) void list.load();
    },
    { immediate: true, flush: 'sync' },
  );

  function filterList(keyword: string, status?: IpStrategyQuery['status']) {
    filter.keyword = keyword.trim();
    filter.status = status;
    page.value = 1;
    if (listActive()) void list.load();
  }

  function goToPage(next: number) {
    page.value = next;
    if (listActive()) void list.load();
  }

  function openUser(id: number, identity?: Pick<AdminUser, 'username' | 'nickname'>) {
    if (!listActive() || editing.value || pendingAction.value || action.busy.value) return;
    userId.value = id;
    selected.value = identity;
    feedback.value = '';
    strategy.clear();
    void strategy.load();
  }

  function queryByInput() {
    validation.value = '';
    const id = validId(searchText.value);
    if (userChoice.value && typeof userChoice.value === 'object') {
      openUser(userChoice.value.id, userChoice.value);
    } else if (id) {
      openUser(id);
    } else {
      validation.value = '请选择用户或输入有效的用户 ID。';
      notify.error(validation.value);
    }
  }

  function searchUsers(value: string) {
    searchText.value = value;
    if (listActive() && permits('user:view:all')) void userSearch.load();
  }

  function edit() {
    if (
      !listActive() ||
      !permits('whitelist:manage') ||
      !userId.value ||
      strategy.loading.value ||
      strategy.error.value
    )
      return;
    const data = strategy.data.value;
    if (!data) return;
    form.ipv4Mode = data?.ipv4_mode ?? 'ALLOW_ALL';
    form.ipv6Mode = data?.ipv6_mode ?? 'ALLOW_ALL';
    form.ipScope = data?.ip_scope ?? 'ALL';
    form.ipv4 = splitAddresses(data?.whitelist ?? [], false);
    form.ipv6 = splitAddresses(data?.whitelist ?? [], true);
    form.remark = data?.remark;
    form.enabled = data?.updated_at ? data.is_enabled : true;
    neverExpire.value = !data?.expire_at;
    expire.value = data?.expire_at ? new Date(data.expire_at) : null;
    action.error.value = '';
    editing.value = true;
  }

  async function write(body: IpStrategyWrite) {
    const id = userId.value;
    const current = strategy.data.value;
    if (!id || !current || !listActive() || !permits('whitelist:manage') || action.busy.value)
      return;
    const generation = requestGeneration;
    const condition = current.updated_at
      ? { expected_updated_at: current.updated_at }
      : { create_only: true };
    let refresh = false;
    feedback.value = '';
    const applied = await action.run(async () => {
      try {
        await saveIpStrategy(id, { ...body, ...condition });
        refresh = true;
      } catch (error) {
        if (generation !== requestGeneration) return;
        if (error instanceof ApiError && error.code === 'IP_STRATEGY_VERSION_CONFLICT') {
          feedback.value = 'IP 策略已变更，已请求刷新；请查看当前规则后重新确认。';
        } else if (!(error instanceof ApiError) || error.status >= 500 || error.status === 408) {
          feedback.value = '提交结果未知，已请求刷新；请核对当前规则后重新确认。';
        } else {
          throw error;
        }
        refresh = true;
      }
    });
    if (applied && refresh && generation === requestGeneration && listActive()) {
      if (feedback.value) notify.warn(feedback.value);
      else notify.success('IP 策略已保存。');
      editing.value = false;
      pendingAction.value = undefined;
      strategy.clear();
      await Promise.all([strategy.load(), list.load()]);
    }
  }

  async function save() {
    if (!neverExpire.value && !expire.value) {
      action.error.value = '请选择过期时间。';
      notify.error(action.error.value);
      return;
    }
    await write({
      ipv4_mode: form.ipv4Mode,
      ipv6_mode: form.ipv6Mode,
      ip_scope: form.ipScope,
      is_enabled: form.enabled,
      remark: form.remark,
      expire_at: neverExpire.value ? null : expire.value?.toISOString(),
      whitelist: [...form.ipv4, ...form.ipv6],
    });
  }

  async function confirmAction() {
    const data = strategy.data.value;
    if (!data?.updated_at || !pendingAction.value) return;
    const reset = pendingAction.value === 'reset';
    const { ipv4_mode, ipv6_mode, ip_scope, is_enabled, remark, expire_at, whitelist } = data;
    await write({
      ipv4_mode: reset ? 'ALLOW_ALL' : ipv4_mode,
      ipv6_mode: reset ? 'ALLOW_ALL' : ipv6_mode,
      ip_scope: reset ? 'ALL' : ip_scope,
      is_enabled: reset ? false : !is_enabled,
      remark,
      expire_at: reset ? null : expire_at,
      whitelist,
    });
  }

  return {
    permits,
    searchText,
    userId,
    userChoice,
    selected,
    userSearch,
    strategy,
    action,
    form,
    neverExpire,
    expire,
    editing,
    pendingAction,
    feedback,
    list,
    page,
    filterList,
    goToPage,
    validation,
    openUser,
    queryByInput,
    searchUsers,
    edit,
    save,
    confirmAction,
  };
}

function initialBatchConfig() {
  return {
    ipv4Mode: 'ALLOW_ALL' as IpMode,
    ipv6Mode: 'ALLOW_ALL' as IpMode,
    ipScope: 'ALL' as IpScope,
    neverExpire: true,
    expireTime: null as Date | null,
    ipv4WhitelistMode: 'unified',
    ipv6WhitelistMode: 'unified',
    ipv4UnifiedWhitelist: [] as string[],
    ipv6UnifiedWhitelist: [] as string[],
    ipv4IndividualInput: '',
    ipv6IndividualInput: '',
  };
}

export function useIpBatch() {
  const userInput = ref('');
  const config = reactive(initialBatchConfig());
  const names = computed(() => userInput.value.split(/\r?\n/).map((name) => name.trim()));
  const draft = computed<IpImport>(() => {
    const ipv4 = config.ipv4IndividualInput.split(/\r?\n/);
    const ipv6 = config.ipv6IndividualInput.split(/\r?\n/);
    return {
      items: names.value.flatMap((username, index) => {
        if (!username) return [];
        const v4 =
          config.ipv4WhitelistMode === 'unified'
            ? config.ipv4UnifiedWhitelist
            : splitIpEntries(ipv4[index] ?? '');
        const v6 =
          config.ipv6WhitelistMode === 'unified'
            ? config.ipv6UnifiedWhitelist
            : splitIpEntries(ipv6[index] ?? '');
        return [
          {
            username,
            ipv4_mode: config.ipv4Mode,
            ipv6_mode: config.ipv6Mode,
            ip_scope: config.ipScope,
            is_enabled: true,
            expire_at: config.neverExpire ? null : config.expireTime?.toISOString(),
            whitelist: [
              ...(config.ipv4Mode === 'WHITELIST' ? v4 : []),
              ...(config.ipv6Mode === 'WHITELIST' ? v6 : []),
            ],
          },
        ];
      }),
    };
  });
  const ready = computed(
    () =>
      draft.value.items.length >= 1 &&
      draft.value.items.length <= 500 &&
      (config.neverExpire || !!config.expireTime),
  );
  const preview = useAdminQuery(() => parseIpImport(draft.value));
  const importing = useAdminAction();
  const confirm = ref(false);
  const success = ref<number>();
  const notify = useNotify();
  watch(
    draft,
    () => {
      preview.clear();
      confirm.value = false;
      success.value = undefined;
    },
    { flush: 'sync' },
  );

  async function apply() {
    const reviewed = preview.data.value;
    if (!confirm.value || !reviewed || reviewed.error_count || !reviewed.items.length) return;
    const items = reviewed.items.map(({ user_id: _id, error: _error, ...item }) => item);
    if (
      await importing.run(async () => {
        success.value = (await importIpStrategies({ items })).imported_count;
        notify.success(`已更新 ${success.value} 条 IP 策略。`);
      })
    ) {
      confirm.value = false;
      preview.clear();
    }
  }

  function reset() {
    Object.assign(config, initialBatchConfig());
    userInput.value = '';
  }

  return { userInput, config, draft, ready, preview, importing, confirm, success, apply, reset };
}
