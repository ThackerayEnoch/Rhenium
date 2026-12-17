import { ChevronLeft, ChevronRight } from 'lucide-react';
import { icon } from './Controls';
export function Pagination({
  total,
  page,
  pageCount,
  onChange,
}: {
  total: number;
  page: number;
  pageCount: number;
  onChange: (page: number) => void;
}) {
  return (
    <nav
      className="flex items-center justify-center gap-1 py-2.5 classic-mobile:gap-[3px]"
      aria-label="分页"
    >
      <span className="mr-3.5 text-classic-small whitespace-nowrap text-classic-subtle">
        共 {total} 题
      </span>
      <button
        className={icon}
        aria-label="上一页"
        disabled={page === 1}
        onClick={() => onChange(page - 1)}
      >
        <ChevronLeft />
      </button>
      {Array.from({ length: pageCount }, (_, i) => (
        <button
          className={`${icon} aria-[current=page]:bg-classic-tint aria-[current=page]:text-classic-green`}
          key={i}
          aria-current={page === i + 1 ? 'page' : undefined}
          onClick={() => onChange(i + 1)}
        >
          {i + 1}
        </button>
      ))}
      <button
        className={icon}
        aria-label="下一页"
        disabled={page === pageCount}
        onClick={() => onChange(page + 1)}
      >
        <ChevronRight />
      </button>
    </nav>
  );
}
