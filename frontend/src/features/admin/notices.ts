import { useApiClient } from '@/api/client';
import { useNotify } from '@/shared/notify';
import { computed, onMounted, ref, watch } from 'vue';
import { useAdminAction, useAdminActor, useAdminQuery } from './requests';
import {
  createAdminNotice,
  deleteAdminNotice,
  listAdminNotices,
  updateAdminNotice,
  type NoticeCreate,
  type NoticeUpdate,
} from './noticesApi';

export function useAdminNotices() {
  const client = useApiClient();
  const notify = useNotify();
  const actor = useAdminActor();
  const page = ref(1);
  const pageSize = 10;
  const rows = useAdminQuery(() => listAdminNotices(page.value, pageSize, client));
  const action = useAdminAction();
  const canManage = computed(() => actor.permits('notice:manage'));

  watch(page, () => void rows.load());
  onMounted(() => void rows.load());

  async function setPage(nextPage: number) {
    page.value = nextPage;
    await rows.load();
  }

  async function create(body: NoticeCreate) {
    if (!canManage.value || action.busy.value) return false;
    const saved = await action.run(() => createAdminNotice(body, client));
    if (saved) {
      notify.success('公告已保存。');
      await rows.load();
    }
    return saved;
  }

  async function update(id: number, body: NoticeUpdate) {
    if (!canManage.value || action.busy.value) return false;
    const saved = await action.run(() => updateAdminNotice(id, body, client));
    if (saved) {
      notify.success('公告已保存。');
      await rows.load();
    }
    return saved;
  }

  async function remove(id: number) {
    if (!canManage.value || action.busy.value) return false;
    const saved = await action.run(() => deleteAdminNotice(id, client));
    if (saved) notify.success('公告已删除。');
    if (saved && page.value > 1 && rows.data.value?.items.length === 1) page.value -= 1;
    else if (saved) await rows.load();
    return saved;
  }

  return { page, pageSize, rows, action, canManage, setPage, create, update, remove };
}
