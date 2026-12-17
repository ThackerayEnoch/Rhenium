import { useState } from 'react';
import { RefreshCw, Search, Shuffle } from 'lucide-react';
import type { CatalogModel, ProblemRow } from '@/features/preview/catalog';
import { Button, Dialog, Empty, Toast, InputGroup, control, filledIcon } from '../Controls';
import { cn } from '@/lib/utils';
import { Pagination } from '../Pagination';
const tones = ['bg-classic-tag', 'bg-[#8b5cf6]', 'bg-[#0284c7]', 'bg-[#0d9488]'];
const badge =
  'inline-block px-classic-unit py-[3.5px] text-classic-small font-bold leading-[18.375px]';
function tagStyle(index: number) {
  return `${badge} rounded-[4px] text-white ${tones[index % tones.length]}`;
}
const summary =
  'summary mb-3.5 overflow-hidden rounded-classic bg-classic-surface p-3.5 shadow-classic-card classic-compact:mb-0';
const subtitle = 'mb-classic-inset text-classic-label font-semibold';
const listPanel = 'mb-3.5 overflow-hidden bg-classic-surface p-3.5 shadow-classic-list';
function rate(p: ProblemRow) {
  return `${((100 * p.accepted) / p.total).toFixed(2)}%`;
}
export function Catalog({ model: m, admin = false }: { model: CatalogModel; admin?: boolean }) {
  const [selected, setSelected] = useState<number>();
  const [detail, setDetail] = useState<ProblemRow>();
  const [confirm, setConfirm] = useState<ProblemRow>();
  const [message, setMessage] = useState('');
  const current = m.rows.find((p) => p.id === selected);
  return (
    <div
      className={
        admin
          ? 'bg-classic-surface p-3.5 shadow-classic-card classic-mobile:p-classic-unit'
          : 'grid grid-cols-[minmax(0,75%)_minmax(0,1fr)] gap-[22px] classic-compact:grid-cols-1'
      }
    >
      <div>
        <Filters model={m} admin={admin} onRandom={() => setDetail(m.random())} />
        <section
          aria-label="题目结果"
          className={admin ? 'p-3.5 classic-mobile:p-classic-unit' : listPanel}
        >
          {m.total === 0 ? (
            <Empty>
              没有符合条件的题目。<button onClick={m.reset}>清空筛选</button>
            </Empty>
          ) : (
            <>
              <div className="overflow-x-auto">
                <table
                  className={`w-full text-left whitespace-nowrap tabular-nums [&_th]:font-semibold [&_:is(td,th)]:border-b [&_:is(td,th)]:border-classic-line [&_:is(td,th)]:px-[17.5px] [&_:is(td,th)]:py-3.5 ${admin ? 'text-classic-small leading-[17.5px]' : ''}`}
                >
                  <thead>
                    <tr>
                      {admin && <th>ID</th>}
                      <th>{admin ? '展示ID' : '题目ID'}</th>
                      <th className={admin ? undefined : 'w-[39%]'}>题目名称</th>
                      <th className={admin ? undefined : 'w-[21%]'}>题目标签</th>
                      {admin ? (
                        <>
                          <th>状态</th>
                          <th>操作</th>
                        </>
                      ) : (
                        <>
                          <th>总提交</th>
                          <th className="w-[9%] min-w-20 whitespace-normal">通过次数</th>
                          <th>通过率</th>
                        </>
                      )}
                    </tr>
                  </thead>
                  <tbody>
                    {m.rows.map((p) => (
                      <tr
                        key={p.id}
                        className="even:bg-classic-soft hover:bg-classic-canvas"
                        onMouseEnter={() => setSelected(p.id)}
                        onFocus={() => setSelected(p.id)}
                      >
                        {admin && <td>{p.id}</td>}
                        <td>P{p.id}</td>
                        <td>
                          <button className="hover:text-classic-link" onClick={() => setDetail(p)}>
                            {p.title}
                          </button>
                        </td>
                        <td>
                          <span className={tagStyle(m.tags.indexOf(p.tag))}>{p.tag}</span>
                        </td>
                        {admin ? (
                          <>
                            <td>
                              <span
                                className={
                                  p.visible
                                    ? 'text-classic-green'
                                    : 'text-classic-small text-classic-subtle'
                                }
                              >
                                {p.visible ? '公开' : '隐藏'}
                              </span>
                            </td>
                            <td>
                              <button
                                className="min-h-[33px] rounded-[4px] bg-classic-action px-3.5 py-classic-unit text-white"
                                onClick={() => setConfirm(p)}
                              >
                                {p.visible ? '隐藏题目' : '公开题目'}
                              </button>
                            </td>
                          </>
                        ) : (
                          <>
                            <td>{p.total}</td>
                            <td>{p.accepted}</td>
                            <td>{rate(p)}</td>
                          </>
                        )}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              <Pagination
                total={m.total}
                page={m.page}
                pageCount={m.pageCount}
                onChange={(n) => m.update('page', String(n))}
              />
            </>
          )}
        </section>
      </div>
      {!admin && <ProblemSummary model={m} current={current} />}
      {detail && (
        <Dialog title={`${detail.id} · ${detail.title}`} close={() => setDetail(undefined)}>
          <p>
            {detail.tag} · 提交 {detail.total} 次 · 通过率 {rate(detail)}
          </p>
        </Dialog>
      )}
      {confirm && (
        <Dialog
          title={confirm.visible ? '隐藏题目？' : '公开题目？'}
          close={() => setConfirm(undefined)}
        >
          <p>仅修改本次预览中的「{confirm.title}」。</p>
          <footer className="flex items-center justify-end gap-[9px]">
            <Button variant="outline" onClick={() => setConfirm(undefined)}>
              取消
            </Button>
            <Button
              onClick={() => {
                m.toggle(confirm.id);
                setConfirm(undefined);
                setMessage('已更新预览状态');
              }}
            >
              确认
            </Button>
          </footer>
        </Dialog>
      )}
      {message && <Toast message={message} clear={() => setMessage('')} />}
    </div>
  );
}

function Filters({
  model: m,
  admin,
  onRandom,
}: {
  model: CatalogModel;
  admin: boolean;
  onRandom: () => void;
}) {
  return (
    <section
      className={cn(
        'filters flex flex-wrap items-center classic-mobile:p-3',
        admin
          ? 'gap-x-3.5 gap-y-7 border-b border-classic-line p-3.5 classic-mobile:gap-3'
          : [listPanel, 'gap-x-[11px] gap-y-3.5 classic-mobile:gap-[9px]'],
      )}
    >
      <h1 className={cn('classic-mobile:mr-auto', admin && 'text-classic-action')}>题目列表</h1>
      {admin && (
        <button
          role="switch"
          aria-label="只显示自己创建的题目"
          title="只显示自己创建的题目"
          aria-checked={m.mine}
          className="h-classic-section w-classic-control rounded-full bg-classic-control p-[3px] after:block after:size-[15px] after:rounded-full after:bg-classic-soft aria-checked:bg-primary aria-checked:after:translate-x-3.5"
          onClick={() => m.update('mine', m.mine ? '' : '1')}
        />
      )}
      <div
        className={`flex min-w-0 items-center ${admin ? 'basis-full flex-wrap gap-[17.5px] classic-mobile:gap-[9px]' : 'flex-1 gap-[11px] classic-mobile:basis-full classic-mobile:flex-wrap'}`}
      >
        <InputGroup
          className={`min-w-[120px] flex-1 classic-mobile:basis-full ${admin ? 'max-w-[224px] classic-mobile:max-w-none' : 'h-[38px] rounded-none'}`}
          trailing={
            <Search
              className={`size-classic-control p-2.5 ${admin ? 'text-classic-addon' : 'border-l border-classic-control text-classic-ink'}`}
            />
          }
          id="problem-query"
          type="search"
          name="keyword"
          autoComplete="off"
          placeholder={admin ? '输入关键词' : '题目名'}
          aria-label="搜索题目"
          value={m.query}
          onChange={(e) => m.update('keyword', e.target.value)}
        />

        {admin && (
          <select
            className={`${control} min-w-[168px] rounded-classic px-classic-inset text-classic-ink`}
            name="visibility"
            aria-label="可见性"
            value={m.visibility}
            onChange={(e) => m.update('visibility', e.target.value)}
          >
            <option value="">全部题目</option>
            <option value="public">公开</option>
            <option value="hidden">隐藏</option>
          </select>
        )}
        <button className={filledIcon} aria-label="重置筛选" onClick={m.reset}>
          <RefreshCw />
        </button>
        {!admin && (
          <Button disabled={!m.total} onClick={onRandom}>
            <Shuffle className="size-3.5" />
            随机一题
          </Button>
        )}
      </div>
      {!admin && (
        <div className="flex w-full flex-wrap items-center gap-classic-inset">
          <strong className="mr-[3.5px] text-[15.75px]">题库</strong>
          {['', ...m.tags.slice(0, 3)].map((t) => (
            <button
              className="h-8 rounded-classic border border-primary/28 px-[9px] py-[5px] text-[13px] text-classic-green hover:bg-classic-tint aria-pressed:bg-classic-tint"
              key={t}
              aria-pressed={t === m.tag}
              onClick={() => m.update('tag', t)}
            >
              {t || '全部'}
            </button>
          ))}
        </div>
      )}
    </section>
  );
}
function ProblemSummary({
  model: m,
  current,
}: {
  model: CatalogModel;
  current: ProblemRow | undefined;
}) {
  return (
    <aside className="sticky top-[84px] mr-classic-unit self-start classic-compact:static classic-compact:row-start-1 classic-compact:mr-0">
      <section className={`${summary} statistics classic-compact:hidden`}>
        <h2 className="mb-3.5 text-center">
          {current?.title ?? '请点击或悬停鼠标至问题行查看提交状态'}
        </h2>
        <div className="flex items-center gap-classic-unit">
          <span
            className={`${badge} w-[38px] rounded-classic bg-classic-tint text-center text-classic-green`}
          >
            AC
          </span>
          <progress
            className="h-[17.5px] min-w-0 flex-1 appearance-none overflow-hidden rounded-classic border-0 bg-classic-line accent-primary"
            value={current?.accepted ?? 0}
            max={current?.total || 1}
            aria-label="通过率"
          />
        </div>
        {current && (
          <p className="mt-2.5 text-classic-subtle">
            提交 {current.total} 次 · 通过 {current.accepted} 次 · {rate(current)}
          </p>
        )}
      </section>
      <section className={`${summary} classic-compact:hidden`}>
        <h2 className={subtitle}>当前题目标签</h2>
        {current && <span className={tagStyle(m.tags.indexOf(current.tag))}>{current.tag}</span>}
      </section>
      <section className={summary}>
        <h2 className={subtitle}>全部标签</h2>
        <div className="flex flex-wrap gap-classic-unit">
          {m.tags.map((tag) => (
            <button
              key={tag}
              className={`${badge} rounded-[4px] bg-classic-tag text-white aria-pressed:outline-2 aria-pressed:outline-offset-1 aria-pressed:outline-classic-ink`}
              aria-pressed={tag === m.tag}
              onClick={() => m.update('tag', tag === m.tag ? '' : tag)}
            >
              {tag || '全部'}
            </button>
          ))}
        </div>
      </section>
    </aside>
  );
}
