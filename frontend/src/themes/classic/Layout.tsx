import { useState, type ReactNode } from 'react';
import { Link, NavLink } from 'react-router';
import {
  BookOpen,
  ChevronRight,
  House,
  Settings,
  List,
  Palette,
  ChevronDown,
  Menu,
  Moon,
  Sun,
  UserRound,
  X,
} from 'lucide-react';
import { paths } from '@/app/routes';
import { useAppearance } from '@/theme/ThemeHost';
import { filledIcon, icon } from './Controls';
import logo from './assets/ujn.svg';
import './classic.css';

const links = [
  ['Home', '首页', House],
  ['Problems', '题目', BookOpen],
  ['AdminProblems', '管理', Settings],
] as const;
const active = 'aria-[current=page]:font-semibold aria-[current=page]:text-primary';
const sideItem =
  'flex items-center gap-classic-unit rounded-classic px-3.5 py-classic-inset text-[14.56px] hover:bg-classic-canvas';
function SkipLink() {
  return (
    <a
      href="#content"
      className="fixed -top-[200px] left-[15px] z-10 bg-classic-surface p-2.5 focus:top-2"
    >
      跳至正文
    </a>
  );
}
function Brand() {
  return (
    <Link
      className="flex w-[182px] items-center gap-2.5 text-[21px] font-medium classic-compact:w-auto classic-mobile:gap-1 classic-mobile:text-[17px]"
      to="/"
    >
      <img className="size-[38px] classic-mobile:w-8" width="40" height="40" src={logo} alt="" />
      UJNOJ{import.meta.env.DEV && <small className="-ml-1 self-end text-[10.5px]">预览</small>}
    </Link>
  );
}
function MenuPopover({
  label,
  trigger,
  children,
  accent = false,
}: {
  label: string;
  trigger: ReactNode;
  children: ReactNode;
  accent?: boolean;
}) {
  return (
    <details
      className="relative"
      onBlur={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget)) e.currentTarget.open = false;
      }}
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.currentTarget.open = false;
          e.currentTarget.querySelector('summary')?.focus();
        }
      }}
    >
      <summary
        aria-label={label}
        className={accent ? filledIcon : `${icon} hover:bg-classic-tint hover:text-classic-green`}
      >
        {trigger}
      </summary>
      <div
        className={`absolute top-[42px] right-0 min-w-[120px] rounded-classic border border-classic-line bg-classic-surface p-[5px] shadow-[0_4px_12px_#0f172a16] ${accent ? 'grid w-[154px] gap-classic-unit' : ''}`}
      >
        {children}
      </div>
    </details>
  );
}
function Tools() {
  const { dark, toggleDark } = useAppearance();
  return (
    <div className="ml-auto flex items-center gap-3.5 classic-mobile:gap-1.5 [&_svg]:size-[17.5px]">
      <button className={icon} aria-label={dark ? '切换浅色' : '切换深色'} onClick={toggleDark}>
        {dark ? <Sun /> : <Moon />}
      </button>
      <MenuPopover label="外观设置" trigger={<Palette />} accent>
        <strong>经典主题</strong>
        {[false, true].map((mode) => (
          <button
            key={String(mode)}
            className="rounded-[5px] p-[5px] aria-pressed:bg-classic-tint aria-pressed:text-classic-green"
            aria-pressed={dark === mode}
            onClick={() => dark !== mode && toggleDark()}
          >
            {mode ? '深色' : '浅色'}
          </button>
        ))}
      </MenuPopover>
      {import.meta.env.DEV && (
        <MenuPopover label="用户菜单" trigger={<UserRound />}>
          <Link
            to={paths.Login}
            className="block rounded-sm px-3 py-1.5 hover:bg-classic-tint"
            onClick={(e) => e.currentTarget.closest('details')?.removeAttribute('open')}
          >
            登录
          </Link>
        </MenuPopover>
      )}
    </div>
  );
}
export function Layout({ children, auth = false }: { children: ReactNode; auth?: boolean }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="classic">
      <SkipLink />
      <header className="top sticky top-0 z-5 flex h-14 items-center gap-classic-unit rounded-classic border border-classic-line bg-classic-surface pr-2.5 pl-classic-section classic-mobile:gap-[5px] classic-mobile:px-3">
        <Brand />
        {!auth && (
          <>
            <nav
              className={`flex items-center gap-classic-unit ${open ? 'classic-mobile:absolute classic-mobile:inset-x-0 classic-mobile:top-full classic-mobile:grid classic-mobile:border-b classic-mobile:border-classic-line classic-mobile:bg-classic-surface classic-mobile:p-2.5' : 'classic-mobile:hidden'}`}
              aria-label="主导航"
            >
              {links.map(
                ([id, label, Icon]) =>
                  (id === 'Home' || import.meta.env.DEV) && (
                    <NavLink
                      className={`${active} flex w-[98px] items-center justify-center gap-classic-unit rounded-classic px-3.5 py-classic-unit text-classic-label font-semibold hover:bg-classic-canvas classic-compact:px-2.5 classic-compact:py-2`}
                      key={id}
                      to={paths[id]}
                      onClick={() => setOpen(false)}
                    >
                      <Icon />
                      {label}
                    </NavLink>
                  ),
              )}
            </nav>
            <button
              className={`${icon} min-[741px]:hidden`}
              aria-expanded={open}
              aria-label="导航菜单"
              onClick={() => setOpen(!open)}
            >
              {open ? <X /> : <Menu />}
            </button>
          </>
        )}
        <Tools />
      </header>
      <main
        id="content"
        tabIndex={-1}
        className={
          auth
            ? 'grid min-h-[calc(100dvh-112px)] place-items-center p-[18px] classic-mobile:grid-cols-1'
            : 'mx-auto w-[calc(100%-56px)] max-w-[1504px] py-7 classic-mobile:w-[calc(100%-24px)] classic-mobile:pt-3.5'
        }
      >
        {children}
      </main>
    </div>
  );
}
export function AdminLayout({ children }: { children: ReactNode }) {
  return (
    <div className="classic flex classic-mobile:block">
      <aside className="sidebar w-[clamp(185px,15vw,280px)] bg-classic-surface py-classic-section pr-classic-unit pl-classic-section classic-mobile:flex classic-mobile:w-full classic-mobile:items-center classic-mobile:justify-between classic-mobile:p-classic-unit">
        <Link to="/" className="block rounded-classic pr-3.5 text-[0px] hover:bg-classic-canvas">
          <img
            className="mx-auto w-[70%] rounded-[50%] bg-white classic-mobile:w-classic-control"
            src={logo}
            alt="UJNOJ"
          />
        </Link>
        <h2 className="mt-10 mb-2.5 text-classic-small classic-mobile:hidden">常规管理</h2>
        <details open className="group classic-mobile:hidden">
          <summary className={sideItem}>
            <BookOpen />
            题目管理
            <ChevronDown className="ml-auto group-open:rotate-180" />
          </summary>
          <NavLink
            className={`${sideItem} ${active} dark:aria-[current=page]:text-classic-green pl-7`}
            to={paths.AdminProblems}
          >
            <List />
            题目列表
          </NavLink>
        </details>
        <Link className={sideItem} to="/">
          <House />
          返回前台
        </Link>
      </aside>
      <div className="h-dvh min-w-0 flex-1 overflow-auto classic-mobile:h-auto">
        <SkipLink />
        <header className="top sticky top-0 z-5 ml-[3.5px] flex h-[49px] items-center gap-classic-unit bg-classic-surface px-3.5 classic-mobile:gap-[5px] classic-mobile:px-2 classic-mobile:[&>div]:gap-0.5">
          <Link to="/" aria-label="首页">
            <House />
          </Link>
          <ChevronRight />
          常规管理
          <ChevronRight />
          题目管理
          <Tools />
        </header>
        <main
          id="content"
          tabIndex={-1}
          className="pt-classic-inset pr-classic-unit pb-3.5 pl-[17.5px] classic-mobile:p-3"
        >
          {children}
        </main>
      </div>
    </div>
  );
}
