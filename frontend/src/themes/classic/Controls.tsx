import { useEffect, useRef, type ReactNode, type ComponentProps } from 'react';
import { X } from 'lucide-react';
import { Button as BaseButton } from '@/components/ui/button';
import { cn } from '@/lib/utils';

export const panel =
  'overflow-hidden rounded-classic-panel border border-classic-line shadow-classic-panel';
export const icon =
  'flex size-classic-control shrink-0 items-center justify-center gap-[9px] rounded-full enabled:hover:bg-classic-tint enabled:hover:text-classic-green';
export const filledIcon =
  'flex size-classic-control shrink-0 items-center justify-center rounded-full bg-primary text-white hover:bg-classic-hover';
export const control =
  'min-h-[37px] border border-classic-control bg-classic-surface shadow-[0_1px_2px_#1212170d]';

export function Button({ className, ...props }: ComponentProps<typeof BaseButton>) {
  return (
    <BaseButton
      {...props}
      className={cn(
        'h-[37px] gap-[7px] rounded-[var(--classic-radius)] px-[10.5px] py-classic-unit text-[14px] leading-[21px] enabled:hover:bg-classic-hover enabled:hover:text-white',
        className,
      )}
    />
  );
}

export function InputGroup({
  leading,
  trailing,
  className,
  ...input
}: ComponentProps<'input'> & { leading?: ReactNode; trailing?: ReactNode }) {
  return (
    <div
      className={cn(
        control,
        'field flex items-center rounded-classic text-classic-subtle focus-within:border-primary focus-within:ring-2 focus-within:ring-classic-tint',
        className,
      )}
    >
      {leading}
      <input
        {...input}
        className="w-0 flex-1 px-classic-inset py-classic-unit text-classic-ink outline-none placeholder:text-classic-subtle focus-visible:outline-none"
      />
      {trailing}
    </div>
  );
}
export function Dialog({
  title,
  children,
  close,
}: {
  title: string;
  children: ReactNode;
  close: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    return () => dialog?.close();
  }, []);
  return (
    <dialog
      ref={ref}
      aria-label={title}
      onCancel={close}
      className={`${panel} bg-classic-surface m-auto w-[min(92vw,440px)] p-[22px] text-classic-ink backdrop:bg-[#0f172a65] [&>p]:my-[18px]`}
    >
      <header className="flex items-center justify-between gap-[9px]">
        <h2>{title}</h2>
        <button className={icon} aria-label="关闭" onClick={close}>
          <X />
        </button>
      </header>
      {children}
    </dialog>
  );
}
export function Empty({ children }: { children: ReactNode }) {
  return (
    <p className="py-12 text-center text-classic-subtle [&_button]:text-classic-link" role="status">
      {children}
    </p>
  );
}
export function Toast({ message, clear }: { message: string; clear: () => void }) {
  useEffect(() => {
    const timer = setTimeout(clear, 3500);
    return () => clearTimeout(timer);
  }, [message, clear]);
  return (
    <div
      role="status"
      className="fixed right-5 bottom-5 flex items-center justify-between gap-[9px] rounded-classic bg-[#047857] px-[18px] py-3.5 text-white"
    >
      {message}
      <button aria-label="关闭提示" onClick={clear}>
        <X />
      </button>
    </div>
  );
}
