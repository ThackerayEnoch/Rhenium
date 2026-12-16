import { useState } from 'react';
import { useSearchParams } from 'react-router';

const samples = [
  ['A + B Problem', '模拟', 2518, 1823],
  ['求圆的面积', '入门', 1982, 1224],
  ['数列求和', '数学', 1820, 1069],
  ['水仙花数', '枚举', 1624, 900],
  ['最大公约数和最小公倍数', '数学', 1459, 774],
  ['回文字符串', '字符串', 1386, 714],
  ['成绩排序', '排序', 1187, 536],
  ['杨辉三角', '递推', 1104, 425],
  ['二分查找', '二分', 896, 421],
  ['最长上升子序列', '动态规划', 835, 351],
  ['最短路径', '图论', 652, 219],
  ['合并区间', '贪心', 615, 312],
] as const;
const problems = samples.map(([title, tag, total, accepted], i) => ({
  id: 1000 + i,
  title,
  mine: i % 3 === 0,
  tag,
  total,
  accepted,
  visible: i !== 3,
}));
const tags = Array.from(new Set(problems.map((p) => p.tag)));
export function useCatalog(admin: boolean) {
  const [params, setParams] = useSearchParams();
  const [toggled, setToggled] = useState<number[]>([]);
  const query = params.get('keyword') ?? '';
  const tag = admin ? '' : (params.get('tag') ?? '');
  const visibility = admin ? (params.get('visibility') ?? '') : '';
  const mine = admin && params.get('mine') === '1';
  const rows = problems
    .map((p) => (toggled.includes(p.id) ? { ...p, visible: !p.visible } : p))
    .filter(
      (p) =>
        (admin || p.visible) &&
        (!mine || p.mine) &&
        (!tag || tag === p.tag) &&
        (!visibility || visibility === (p.visible ? 'public' : 'hidden')) &&
        `${p.id} ${p.title}`.toLowerCase().includes(query.trim().toLowerCase()),
    );
  const pageCount = Math.max(1, Math.ceil(rows.length / 8));
  const page = Math.min(
    pageCount,
    Math.max(1, Number.parseInt(params.get('page') ?? '1', 10) || 1),
  );
  function update(key: string, value: string) {
    const next = new URLSearchParams(params);
    if (value) next.set(key, value);
    else next.delete(key);
    if (key !== 'page') next.delete('page');
    setParams(next, { replace: true });
  }
  return {
    query,
    tag,
    visibility,
    mine,
    tags,
    page,
    pageCount,
    total: rows.length,
    rows: rows.slice((page - 1) * 8, page * 8),
    update,
    reset: () => setParams({}),
    toggle: (id: number) =>
      setToggled((ids) => (ids.includes(id) ? ids.filter((i) => i !== id) : [...ids, id])),
    random: () => rows[Math.floor(Math.random() * rows.length)],
  };
}
export type CatalogModel = ReturnType<typeof useCatalog>;
export type ProblemRow = CatalogModel['rows'][number];
