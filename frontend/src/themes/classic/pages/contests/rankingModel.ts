import type { components } from '@/api/generated/schema';
import { formatContestTime } from './presentation';

export type RankRow = components['schemas']['RankRowDto'];
export type RankCell = components['schemas']['RankCellDto'];
export type RankProblem = components['schemas']['RankProblemDto'];
export type RankedRow = RankRow & { rank: number };
export type RowFilter = 'all' | 'solved' | 'scored';
export type PenaltyUnit = 'minutes' | 'hhmm';

export interface ProblemColumnStats {
  acCount: number;
  scoredCount: number;
}

export interface RankFilterCounts {
  all: number;
  solved: number;
  scored: number;
}

export function hasScoredAttempt(cell: RankCell | undefined): boolean {
  return Boolean(cell && (cell.is_solved || cell.wrong_tries > 0));
}

export function attempts(cell: RankCell): number {
  return cell.wrong_tries + Number(cell.is_solved);
}

export function formatElapsedMinutes(minutes: number | null | undefined): string {
  if (typeof minutes !== 'number' || !Number.isFinite(minutes)) return '';
  const safe = Math.max(0, Math.floor(minutes));
  const hours = Math.floor(safe / 60);
  const mins = safe % 60;
  return `${String(hours).padStart(2, '0')}:${String(mins).padStart(2, '0')}`;
}

export function formatPenalty(minutes: number, unit: PenaltyUnit): string {
  return unit === 'hhmm' ? formatElapsedMinutes(minutes) : String(minutes);
}

export function computeProblemStats(
  problems: readonly RankProblem[],
  rows: readonly RankedRow[],
): ProblemColumnStats[] {
  return problems.map((_, index) => {
    let acCount = 0;
    let scoredCount = 0;
    for (const row of rows) {
      const cell = row.problems[index];
      if (cell?.is_solved) acCount += 1;
      if (hasScoredAttempt(cell)) scoredCount += 1;
    }
    return { acCount, scoredCount };
  });
}

export function computeFilterCounts(rows: readonly RankedRow[]): RankFilterCounts {
  let solved = 0;
  let scored = 0;
  for (const row of rows) {
    if (row.solved_count > 0) solved += 1;
    if (row.problems.some((cell) => hasScoredAttempt(cell))) scored += 1;
  }
  return { all: rows.length, solved, scored };
}

export function filterRankRows(
  rows: readonly RankedRow[],
  searchQuery: string,
  rowFilter: RowFilter,
): RankedRow[] {
  const query = searchQuery.trim().toLowerCase();
  return rows.filter((row) => {
    if (rowFilter === 'solved' && row.solved_count === 0) return false;
    if (rowFilter === 'scored' && !row.problems.some((cell) => hasScoredAttempt(cell))) {
      return false;
    }
    if (
      query &&
      !row.username.toLowerCase().includes(query) &&
      !row.nickname.toLowerCase().includes(query)
    ) {
      return false;
    }
    return true;
  });
}

export function formatUpdatedTime(raw: string | null | undefined): string {
  if (typeof raw !== 'string') return '';
  const timestamp = Date.parse(raw);
  if (!Number.isFinite(timestamp)) return '';
  return new Date(timestamp).toLocaleTimeString('zh-CN', {
    hour12: false,
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  });
}

export function problemHeaderTooltip(
  problem: RankProblem | undefined,
  stats: ProblemColumnStats | undefined,
): string {
  if (!problem || !stats) return '';
  return `${problem.title}（AC ${stats.acCount} / 计分尝试 ${stats.scoredCount} 人，仅统计 AC 或有计罚错误）`;
}

export function penaltyTooltip(row: RankedRow): string | undefined {
  if (!row.last_ac_at) return '暂无 AC 记录';
  const parsed = Date.parse(row.last_ac_at);
  if (!Number.isFinite(parsed)) return undefined;
  return `最后 AC 时间：${formatContestTime(row.last_ac_at)}`;
}

export function rankBadgeClass(placement: number): string {
  const base =
    'inline-flex h-[1.625rem] min-w-[1.75rem] items-center justify-center rounded-full px-1.5 font-semibold tabular-nums';
  if (placement === 1) {
    return `${base} border border-amber-500 bg-amber-100 text-amber-800 dark:border-amber-400/50 dark:bg-amber-500/20 dark:text-amber-300`;
  }
  if (placement === 2) {
    return `${base} border border-slate-400 bg-slate-100 text-slate-700 dark:border-slate-400/50 dark:bg-slate-400/20 dark:text-slate-200`;
  }
  if (placement === 3) {
    return `${base} border border-orange-400 bg-orange-100 text-orange-800 dark:border-orange-400/50 dark:bg-orange-400/20 dark:text-orange-300`;
  }
  return base;
}

export function cellSurfaceClass(cell: RankCell): string {
  if (!attempts(cell)) return '';
  if (cell.is_first_blood) {
    return 'rank-cell-fb bg-emerald-600 text-white dark:bg-emerald-700 dark:text-emerald-50';
  }
  if (cell.is_solved) {
    return 'rank-cell-ac bg-emerald-50 text-emerald-700 dark:bg-emerald-950/50 dark:text-emerald-300';
  }
  return 'rank-cell-wa bg-rose-50 text-rose-700 dark:bg-rose-950/50 dark:text-rose-300';
}
