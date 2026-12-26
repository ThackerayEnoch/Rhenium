import { expect, it, vi } from 'vite-plus/test';
import { useContestLineup } from './contestLineup';

vi.mock('./requests', () => ({
  useAdminQuery: () => ({ data: { value: undefined }, load: vi.fn(), clear: vi.fn() }),
}));

it('replaces a selection by ID while retaining existing order and limits', () => {
  const lineup = useContestLineup();
  lineup.hydrate([
    { problem_id: 10, display_seq: 1, time_limit_ms: 1400 },
    { problem_id: 11, display_seq: 0, stack_limit_mb: 256 },
    { problem_id: 12, display_seq: 2, memory_limit_mb: 128 },
  ]);
  lineup.replaceSelection([
    { id: 10, title: '第二题' },
    { id: 14, title: '新题' },
    { id: 11, title: '第一题' },
    { id: 14, title: '新题' },
  ]);
  expect(lineup.problems.value).toEqual([
    { problem_id: 11, display_seq: 0, stack_limit_mb: 256 },
    { problem_id: 10, display_seq: 1, time_limit_ms: 1400 },
    { problem_id: 14, display_seq: 2 },
  ]);
  expect(lineup.title(14)).toBe('新题');
  lineup.remove(10);
  expect(lineup.problems.value.at(-1)?.display_seq).toBe(1);
  expect(lineup.validate()).toBe('');
});

it('permits inherited and inclusive limits and reports malformed fetched draft values', () => {
  const lineup = useContestLineup();
  lineup.hydrate([
    {
      problem_id: 10,
      display_seq: 0,
      time_limit_ms: 100,
      memory_limit_mb: null,
      stack_limit_mb: 2048,
    },
    { problem_id: 12, display_seq: 1, time_limit_ms: 30000, memory_limit_mb: 16 },
  ]);
  expect(lineup.validate()).toBe('');
  const second = lineup.problems.value[1];
  if (!second) throw new Error('Missing second problem');
  second.display_seq = 0;
  expect(lineup.validate()).toContain('题号须从 0 连续排列');
  second.display_seq = 1;
  second.stack_limit_mb = 16.5;
  expect(lineup.validate()).toContain('题目 12：栈限制');
  second.stack_limit_mb = undefined;
  second.memory_limit_mb = 15;
  expect(lineup.validate()).toContain('题目 12：内存限制');
});
