import { Link } from 'react-router';
import { Layout } from '../Layout';
import { panel } from '../Controls';
function ErrorPage({ code, title }: { code: number; title: string }) {
  return (
    <Layout>
      <section
        className={`${panel} bg-classic-surface grid min-h-[55vh] content-center place-items-center gap-[18px] p-[18px]`}
      >
        <strong className="text-[64px] text-classic-green">{code}</strong>
        <h1>{title}</h1>
        <Link className="text-classic-link" to="/">
          返回首页
        </Link>
      </section>
    </Layout>
  );
}
export function Forbidden() {
  return <ErrorPage code={403} title="没有权限访问此页面" />;
}
export function NotFound() {
  return <ErrorPage code={404} title="找不到这个页面" />;
}
