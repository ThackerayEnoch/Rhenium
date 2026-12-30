<script setup lang="ts">
import { onUnmounted, ref, watch } from 'vue';
import Button from 'primevue/button';
import ToggleSwitch from 'primevue/toggleswitch';
import type { RankRefreshSnapshot } from './rankingModel';

const props = defineProps<{
  contestId: number;
  refreshSnapshot?: RankRefreshSnapshot;
  loading: boolean;
}>();

const emit = defineEmits<{
  reload: [];
}>();

const autoRefresh = ref(true);
const remainingSeconds = ref(0);
let refreshTimer: ReturnType<typeof setTimeout> | undefined;
let positiveCooldownExpired = false;

function clearRefreshCountdown() {
  clearTimeout(refreshTimer);
  refreshTimer = undefined;
  positiveCooldownExpired = false;
  remainingSeconds.value = 0;
}

function maybeTriggerAutoRefresh(targetContestId: number) {
  if (
    !positiveCooldownExpired ||
    !autoRefresh.value ||
    props.contestId !== targetContestId ||
    props.loading
  ) {
    return;
  }
  positiveCooldownExpired = false;
  emit('reload');
}

function handleManualReload() {
  positiveCooldownExpired = false;
  emit('reload');
}

watch(
  () => props.contestId,
  () => {
    clearRefreshCountdown();
    autoRefresh.value = true;
  },
  { flush: 'sync' },
);

watch(
  () => props.refreshSnapshot,
  (snapshot) => {
    clearRefreshCountdown();
    if (!snapshot || snapshot.seq <= 0 || snapshot.contestId !== props.contestId) return;
    if (typeof snapshot.cacheExpiresAt !== 'string' || typeof snapshot.serverTime !== 'string') {
      return;
    }
    const expiresMs = Date.parse(snapshot.cacheExpiresAt);
    const serverMs = Date.parse(snapshot.serverTime);
    if (!Number.isFinite(expiresMs) || !Number.isFinite(serverMs)) return;
    const initialDelayMs = Math.max(0, expiresMs - serverMs);
    if (initialDelayMs <= 0) return;

    const targetContestId = snapshot.contestId;
    const localExpiresAt = Date.now() + initialDelayMs;

    function tick() {
      const remainingMs = Math.max(0, localExpiresAt - Date.now());
      remainingSeconds.value = Math.ceil(remainingMs / 1000);
      if (remainingMs > 0) {
        refreshTimer = setTimeout(tick, remainingMs % 1000 || 1000);
        return;
      }
      refreshTimer = undefined;
      positiveCooldownExpired = true;
      maybeTriggerAutoRefresh(targetContestId);
    }
    tick();
  },
  { immediate: true },
);

watch(autoRefresh, (enabled) => {
  if (enabled) maybeTriggerAutoRefresh(props.contestId);
});

onUnmounted(() => {
  clearRefreshCountdown();
});
</script>

<template>
  <span
    v-if="remainingSeconds > 0"
    class="inline-flex min-w-[9.5rem] items-center justify-center rounded-full border border-surface-200 bg-surface-100 px-3 py-1 text-center text-xs font-medium text-muted-color tabular-nums dark:border-surface-700 dark:bg-surface-800"
  >
    数据更新倒计时: {{ remainingSeconds }}秒
  </span>
  <span
    v-else
    class="inline-flex min-w-[9.5rem] items-center justify-center rounded-full border border-emerald-200 bg-emerald-50 px-3 py-1 text-center text-xs font-medium text-emerald-700 tabular-nums dark:border-emerald-800 dark:bg-emerald-950/50 dark:text-emerald-300"
  >
    可获取最新数据
  </span>
  <span
    v-if="refreshSnapshot?.updatedAtLabel"
    class="text-xs text-muted-color"
    :title="refreshSnapshot.cachedAt ? `缓存时间：${refreshSnapshot.cachedAt}` : undefined"
  >
    上次更新: {{ refreshSnapshot.updatedAtLabel }}
  </span>
  <Button
    v-if="!autoRefresh"
    label="刷新"
    icon="pi pi-refresh"
    size="small"
    :disabled="loading || remainingSeconds > 0"
    severity="secondary"
    outlined
    @click="handleManualReload"
  />
  <label
    for="contest-rank-auto-refresh"
    class="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-surface-200 bg-surface-50 px-2 py-0.5 text-xs text-color dark:border-surface-700 dark:bg-surface-800/70"
    title="默认开启：倒计时归零后自动刷新，关闭后显示手动刷新按钮"
  >
    <ToggleSwitch v-model="autoRefresh" input-id="contest-rank-auto-refresh" />
    <span>自动刷新</span>
  </label>
</template>
