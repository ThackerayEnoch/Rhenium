import type { RouteLocationRaw } from 'vue-router';
import type { components } from '@/api/generated/schema';
import { formatContestTime, sequenceLabel } from './presentation';

export type ContestRank = components['schemas']['ContestRankDto'];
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

export interface PreparedRankProblem {
  readonly problemId: number;
  readonly displaySeq: number;
  readonly seqLabel: string;
  readonly title: string;
  readonly acCount: number;
  readonly scoredCount: number;
  readonly tooltip: string;
  readonly ariaLabel: string;
  readonly route: RouteLocationRaw;
}

export interface PreparedRankCell {
  readonly attempts: number;
  readonly isFirstBlood: boolean;
  readonly primaryText: string;
  readonly triesText: string;
  readonly tdSurfaceClass: string;
  readonly innerTextClass: string;
  readonly href?: string;
}

export interface PreparedRankRow {
  readonly rank: number;
  readonly user_id: number;
  readonly username: string;
  readonly nickname: string;
  readonly solved_count: number;
  readonly total_penalty_mins: number;
  readonly last_ac_at?: string | null;
  readonly searchKey: string;
  readonly hasScored: boolean;
  readonly rankBadgeClass: string;
  readonly penaltyMinutesText: string;
  readonly penaltyHhmmText: string;
  readonly penaltyTooltip?: string;
  readonly submissionsRoute?: RouteLocationRaw;
  readonly cells: readonly PreparedRankCell[];
}

export interface PreparedRankSnapshot {
  readonly problems: readonly PreparedRankProblem[];
  readonly rows: readonly PreparedRankRow[];
  readonly filterCounts: Readonly<RankFilterCounts>;
}

export interface RankRefreshSnapshot {
  readonly contestId: number;
  readonly seq: number;
  readonly serverTime?: string | null;
  readonly cacheExpiresAt?: string | null;
  readonly cachedAt?: string | null;
  readonly updatedAtLabel: string;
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

export function matchesPreparedRow(
  row: PreparedRankRow,
  normalizedQuery: string,
  rowFilter: RowFilter,
): boolean {
  if (rowFilter === 'solved' && row.solved_count === 0) return false;
  if (rowFilter === 'scored' && !row.hasScored) return false;
  if (normalizedQuery && !row.searchKey.includes(normalizedQuery)) return false;
  return true;
}

export function filterPreparedRows(
  rows: readonly PreparedRankRow[],
  searchQuery: string,
  rowFilter: RowFilter,
): readonly PreparedRankRow[] {
  const normalizedQuery = searchQuery.trim().toLowerCase();
  if (!normalizedQuery && rowFilter === 'all') return rows;
  return rows.filter((row) => matchesPreparedRow(row, normalizedQuery, rowFilter));
}

export function areRankSnapshotsEqual(prev: ContestRank, next: ContestRank): boolean {
  if (prev === next) return true;
  if (prev.problems.length !== next.problems.length || prev.rows.length !== next.rows.length) {
    return false;
  }
  for (let i = 0; i < prev.problems.length; i += 1) {
    const a = prev.problems[i];
    const b = next.problems[i];
    if (
      !a ||
      !b ||
      a.problem_id !== b.problem_id ||
      a.display_seq !== b.display_seq ||
      a.title !== b.title
    ) {
      return false;
    }
  }
  for (let i = 0; i < prev.rows.length; i += 1) {
    const a = prev.rows[i];
    const b = next.rows[i];
    if (
      !a ||
      !b ||
      a.user_id !== b.user_id ||
      a.username !== b.username ||
      a.nickname !== b.nickname ||
      a.solved_count !== b.solved_count ||
      a.total_penalty_mins !== b.total_penalty_mins ||
      (a.last_ac_at ?? null) !== (b.last_ac_at ?? null) ||
      a.problems.length !== b.problems.length
    ) {
      return false;
    }
    for (let j = 0; j < a.problems.length; j += 1) {
      const ca = a.problems[j];
      const cb = b.problems[j];
      if (
        !ca ||
        !cb ||
        ca.is_solved !== cb.is_solved ||
        ca.is_first_blood !== cb.is_first_blood ||
        ca.wrong_tries !== cb.wrong_tries ||
        (ca.solved_time_mins ?? null) !== (cb.solved_time_mins ?? null) ||
        (ca.solved_submission_id ?? null) !== (cb.solved_submission_id ?? null)
      ) {
        return false;
      }
    }
  }
  return true;
}

export function prepareRankSnapshot(
  rank: ContestRank,
  contestId: number,
  canManage: boolean,
  resolveHref: (to: RouteLocationRaw) => string,
): PreparedRankSnapshot {
  const problemCount = rank.problems.length;
  const acCounts = Array.from({ length: problemCount }, () => 0);
  const scoredCounts = Array.from({ length: problemCount }, () => 0);
  let solvedRows = 0;
  let scoredRows = 0;

  const rows: PreparedRankRow[] = rank.rows.map((row, rowIndex) => {
    const placement = rowIndex + 1;
    let hasScored = false;
    const cells: PreparedRankCell[] = rank.problems.map((problem, problemIndex) => {
      const cell = row.problems[problemIndex] ?? {
        is_solved: false,
        is_first_blood: false,
        wrong_tries: 0,
      };
      const cellAttempts = attempts(cell);
      if (cell.is_solved) {
        acCounts[problemIndex] = (acCounts[problemIndex] ?? 0) + 1;
      }
      if (hasScoredAttempt(cell)) {
        hasScored = true;
        scoredCounts[problemIndex] = (scoredCounts[problemIndex] ?? 0) + 1;
      }

      let href: string | undefined;
      if (canManage) {
        if (cell.solved_submission_id) {
          href = resolveHref({
            name: 'Submission',
            params: { submissionId: cell.solved_submission_id },
          });
        } else if (cell.wrong_tries) {
          href = resolveHref({
            name: 'ContestSubmissions',
            params: { contestId },
            query: { user_id: row.user_id, problem_id: problem.problem_id },
          });
        }
      }

      return Object.freeze({
        attempts: cellAttempts,
        isFirstBlood: cell.is_first_blood,
        primaryText: cellAttempts
          ? cell.is_solved
            ? formatElapsedMinutes(cell.solved_time_mins)
            : `-${cell.wrong_tries}`
          : '',
        triesText: cellAttempts ? `${cellAttempts} ${cellAttempts === 1 ? 'try' : 'tries'}` : '',
        tdSurfaceClass: cellTdSurfaceClass(cell),
        innerTextClass: cellInnerTextClass(cell),
        href,
      });
    });

    if (row.solved_count > 0) solvedRows += 1;
    if (hasScored) scoredRows += 1;

    return Object.freeze({
      rank: placement,
      user_id: row.user_id,
      username: row.username,
      nickname: row.nickname,
      solved_count: row.solved_count,
      total_penalty_mins: row.total_penalty_mins,
      last_ac_at: row.last_ac_at,
      searchKey: `${row.username}\0${row.nickname}`.toLowerCase(),
      hasScored,
      rankBadgeClass: rankBadgeClass(placement),
      penaltyMinutesText: String(row.total_penalty_mins),
      penaltyHhmmText: formatElapsedMinutes(row.total_penalty_mins),
      penaltyTooltip: penaltyTooltip({ ...row, rank: placement }),
      submissionsRoute:
        row.solved_count !== 0
          ? Object.freeze({
              name: 'ContestSubmissions',
              params: { contestId },
              query: { user_id: row.user_id },
            })
          : undefined,
      cells: Object.freeze(cells),
    });
  });

  const problems: PreparedRankProblem[] = rank.problems.map((problem, index) => {
    const seqLabel = sequenceLabel(problem.display_seq);
    const stats: ProblemColumnStats = {
      acCount: acCounts[index] ?? 0,
      scoredCount: scoredCounts[index] ?? 0,
    };
    return Object.freeze({
      problemId: problem.problem_id,
      displaySeq: problem.display_seq,
      seqLabel,
      title: problem.title,
      acCount: stats.acCount,
      scoredCount: stats.scoredCount,
      tooltip: problemHeaderTooltip(problem, stats),
      ariaLabel: `题目 ${seqLabel} ${problem.title}`,
      route: Object.freeze({
        name: 'ContestProblem',
        params: { contestId, seq: problem.display_seq },
      }),
    });
  });

  return Object.freeze({
    problems: Object.freeze(problems),
    rows: Object.freeze(rows),
    filterCounts: Object.freeze({
      all: rows.length,
      solved: solvedRows,
      scored: scoredRows,
    }),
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

export function penaltyTooltip(row: Pick<RankRow, 'last_ac_at'>): string | undefined {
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

export function cellTdSurfaceClass(cell: RankCell): string {
  if (!attempts(cell)) return '';
  if (cell.is_first_blood) return 'rank-cell-fb';
  if (cell.is_solved) return 'rank-cell-ac';
  return 'rank-cell-wa';
}

export function cellInnerTextClass(cell: RankCell): string {
  if (!attempts(cell)) return '';
  if (cell.is_first_blood) return 'text-white dark:text-emerald-50';
  if (cell.is_solved) return 'text-emerald-700 dark:text-emerald-300';
  return 'text-rose-700 dark:text-rose-300';
}
