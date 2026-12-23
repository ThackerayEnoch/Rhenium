import { afterEach, expect, it, vi } from 'vite-plus/test';
import { createApp, nextTick, ref, type App } from 'vue';
import { createMemoryHistory, createRouter } from 'vue-router';
import PrimeVue from 'primevue/config';
import ConfirmationService from 'primevue/confirmationservice';
import ProblemList from './ProblemList.vue';

const loadPage = vi.fn();
vi.mock('@/features/admin/problems', () => ({
  useAdminProblemList: () => ({
    request: {
      data: ref({ items: [{ id: 1, display_id: 'A', title: '样例题', tags: [] }], total: 1 }),
      loading: ref(false),
      error: ref(''),
    },
    tags: { data: ref([]), error: ref('') },
    change: { busy: ref(false) },
    page: ref(1),
    size: 10,
    keyword: ref(''),
    own: ref(false),
    visibility: ref(undefined),
    tagId: ref(undefined),
    judgeMode: ref(undefined),
    canEdit: ref(false),
    canCreate: ref(false),
    canTest: ref(false),
    loadPage,
  }),
}));

let app: App | undefined;
let root: HTMLDivElement | undefined;
afterEach(() => {
  app?.unmount();
  root?.remove();
});

it('associates the visible own-only label with the switch and keeps the Classic link style', async () => {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: ProblemList },
      { path: '/problems/:problemId', name: 'Problem', component: ProblemList },
    ],
  });
  await router.push('/');
  root = document.createElement('div');
  document.body.append(root);
  app = createApp(ProblemList).use(PrimeVue).use(ConfirmationService).use(router);
  app.mount(root);

  const label = root.querySelector<HTMLLabelElement>('label[for="own-problems-switch"]');
  const control = root.querySelector<HTMLInputElement>('#own-problems-switch');
  expect(label?.textContent?.trim()).toBe('只显示自己创建的题目');
  expect(label?.control).toBe(control);
  control?.click();
  await nextTick();
  expect(control?.checked).toBe(true);
  expect(loadPage).toHaveBeenCalledWith(1);
  const link = [...root.querySelectorAll('a')].find(
    (element) => element.textContent?.trim() === '样例题',
  );
  expect(link?.className).toContain('text-blue-400 hover:text-blue-600');
  expect(root.textContent).not.toContain('添加远程OJ题目');
  expect(root.textContent).not.toContain('最后编辑核心配置');
});
