import { utils } from 'xlsx';
import type { components } from '@/api/generated/schema';
import { sequenceLabel } from './presentation';

type Rank = components['schemas']['ContestRankDto'];
type Cell = components['schemas']['RankCellDto'];
export type RankExportKind = 'solved' | 'unsolved' | 'all';

const filenameLabels: Record<RankExportKind, string> = {
  solved: '已做名单',
  unsolved: '未做名单',
  all: '全部名单',
};

function cellText(cell: Cell | undefined) {
  if (!cell) return '';
  const time = cell.is_solved ? (cell.solved_time_mins ?? '') : '';
  return `${time}${cell.wrong_tries > 0 ? `(-${cell.wrong_tries})` : ''}`;
}

export function buildRankExport(rank: Rank, contestTitle: string, kind: RankExportKind) {
  const headers = [
    '排名',
    '用户名',
    '姓名',
    '解题数',
    '总罚时',
    ...rank.problems.map((problem) => sequenceLabel(problem.display_seq)),
  ];
  const rows = rank.rows
    .map((row, index) => ({ row, placement: index + 1 }))
    .filter(({ row }) => {
      if (kind === 'all') return true;
      return kind === 'solved' ? row.solved_count > 0 : row.solved_count === 0;
    })
    .map(({ row, placement }) => [
      placement,
      row.username,
      row.nickname,
      row.solved_count,
      row.total_penalty_mins,
      ...rank.problems.map((_, index) => cellText(row.problems[index])),
    ]);
  const workbook = utils.book_new();
  utils.book_append_sheet(workbook, utils.aoa_to_sheet([headers, ...rows]), '排行榜');

  const safeTitle = Array.from(contestTitle.trim().replace(/[/\\:*?"<>|]/g, '_'))
    .filter((character) => character.charCodeAt(0) >= 32 && character.charCodeAt(0) !== 127)
    .slice(0, 56)
    .join('')
    .replace(/^[. ]+|[. ]+$/g, '');
  const filename = `排行榜_${safeTitle || '竞赛'}_${filenameLabels[kind]}.xlsx`;
  return { workbook, filename };
}
