import { useApiClient } from '@/api/client';
import { computed, ref, watch, type Ref } from 'vue';
import { ApiError } from '@/api/errors';
import { getContestStatistics, getContestStudentStatistics } from './contestApi';
import { useAdminQuery } from './requests';

export function useAdminContestStatistics(id: Ref<number | undefined>) {
  const client = useApiClient();
  const page = ref(1);
  const pageSize = 20;
  const statistics = useAdminQuery(() => {
    if (id.value === undefined) throw new ApiError(404, 'CONTEST_NOT_FOUND');
    return getContestStatistics(id.value, client);
  });
  const students = useAdminQuery(() => {
    if (id.value === undefined) throw new ApiError(404, 'CONTEST_NOT_FOUND');
    return getContestStudentStatistics(id.value, page.value, pageSize, client);
  });
  const canViewStudents = computed(
    () => statistics.data.value?.can_view_student_statistics === true,
  );

  async function setStudentPage(nextPage: number) {
    if (!canViewStudents.value) return;
    page.value = nextPage;
    students.clear();
    await students.load();
  }

  watch(
    canViewStudents,
    (allowed) => {
      students.clear();
      page.value = 1;
      if (allowed) void students.load();
    },
    { flush: 'sync' },
  );

  watch(
    id,
    () => {
      statistics.clear();
      void statistics.load();
    },
    { immediate: true, flush: 'sync' },
  );

  return { statistics, students, page, pageSize, canViewStudents, setStudentPage };
}
