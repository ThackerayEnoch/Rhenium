import { describe, expect, it, vi } from 'vite-plus/test';
import {
  lastProblemPage,
  problemQueryFromRoute,
  problemRouteQuery,
  randomProblemPage,
} from './state';

describe('problem query state', () => {
  it('normalizes route filters and preserves the legacy page size', () => {
    expect(problemQueryFromRoute({ page: '2', keyword: '  graph ', tag_id: '7' })).toEqual({
      page: 2,
      page_size: 30,
      keyword: 'graph',
      tag_id: 7,
    });
    expect(problemRouteQuery({ page: 1, keyword: '', tag_id: undefined })).toEqual({});
  });

  it('calculates safe page boundaries and random pages', () => {
    expect(lastProblemPage(0)).toBe(1);
    expect(lastProblemPage(31)).toBe(2);
    vi.spyOn(Math, 'random').mockReturnValue(0.5);
    expect(randomProblemPage(61)).toBe(2);
    vi.restoreAllMocks();
  });
});
