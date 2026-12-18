import { ref } from 'vue';
import { deleteAdminTag, listAdminTags, saveAdminTag, type TagWrite } from './problemApi';
import { useAdminAction, useAdminQuery } from './requests';

export function useTagManagement() {
  const search = ref('');
  const filter = ref('');
  const query = useAdminQuery(() => listAdminTags(filter.value || undefined));
  const action = useAdminAction();

  function refresh() {
    filter.value = search.value.trim();
    return query.load();
  }

  async function save(id: number | undefined, tag: TagWrite) {
    const written = await action.run(() => saveAdminTag(id, { ...tag, name: tag.name.trim() }));
    if (written) await query.load();
    return written;
  }

  async function remove(id: number) {
    if (await action.run(() => deleteAdminTag(id))) await query.load();
  }

  void refresh();
  return { search, query, action, refresh, save, remove };
}
