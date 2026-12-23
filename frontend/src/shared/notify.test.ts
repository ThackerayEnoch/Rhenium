import { afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, nextTick } from 'vue';
import ToastService from 'primevue/toastservice';
import { useNotify } from './notify';

afterEach(() => vi.useRealTimers());

it('deduplicates matching messages across consumers for 500ms and uses the severity presets', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  const app = createApp({}).use(ToastService);
  const add = vi.spyOn(app.config.globalProperties.$toast, 'add');
  const first = app.runWithContext(useNotify);
  const second = app.runWithContext(useNotify);
  first.success('完成');
  first.info('信息');
  first.warn('请确认');
  first.error('请求失败', '请重试');
  second.error('请求失败', '请重试');
  second.error('请求失败', '请刷新');
  first.error('完成');
  await nextTick();
  expect(add.mock.calls.map(([{ severity, life }]) => [severity, life])).toEqual([
    ['success', 3000],
    ['info', 3500],
    ['warn', 4500],
    ['error', 5500],
    ['error', 5500],
    ['error', 5500],
  ]);
  expect(add.mock.calls.every(([message]) => message.group === undefined)).toBe(true);

  vi.advanceTimersByTime(499);
  second.error('请求失败', '请重试');
  await nextTick();
  expect(add).toHaveBeenCalledTimes(6);
  vi.advanceTimersByTime(1);
  second.error('请求失败', '请重试');
  await nextTick();
  expect(add).toHaveBeenCalledTimes(7);
});
