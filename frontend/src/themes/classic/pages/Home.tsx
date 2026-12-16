import { useState } from 'react';
import type { View } from '@/theme/pages';
import { Layout } from '../Layout';
import { Dialog, Empty, panel } from '../Controls';
import banner from '../assets/logo.png';

const Home: View<'Home'> = ({ model: { notices } }) => {
  const [index, setIndex] = useState(-1);
  const notice = notices[index];
  return (
    <Layout>
      <div className="mx-auto mt-7 grid max-w-[1092px] gap-7 classic-mobile:mt-0 classic-mobile:gap-4">
        <div className={`banner ${panel} bg-white p-3.5 classic-mobile:p-1.5`}>
          <img
            className="h-56 w-full rounded-classic-panel object-cover max-[1101px]:h-auto"
            src={banner}
            width="883"
            height="197"
            alt="济南大学程序在线评测系统"
          />
        </div>
        <section className={`notices ${panel} bg-classic-surface`}>
          <h1 className="border-b border-classic-line bg-classic-soft px-classic-section py-3.5">
            系统公告
          </h1>
          {notices.length === 0 ? (
            <Empty>暂无公告</Empty>
          ) : (
            <ul className="divide-y divide-classic-line">
              {notices.map((item, i) => (
                <li
                  className="flex items-center justify-between gap-4 px-classic-section py-classic-inset hover:bg-classic-soft classic-mobile:p-3"
                  key={item.title}
                >
                  <button
                    className="text-left hover:text-classic-green"
                    onClick={() => setIndex(i)}
                  >
                    {item.title}
                  </button>
                  <time className="text-classic-small whitespace-nowrap text-classic-subtle">
                    {item.date}
                  </time>
                </li>
              ))}
            </ul>
          )}
        </section>
        <footer className="border-t border-classic-line pt-7 text-center text-classic-small [&_a]:mx-[3.5px] [&_a]:text-classic-link">
          推荐浏览器：Chrome Edge Firefox
          <br />
          {new Date().getFullYear()} UJNOJ | 部分功能基于{' '}
          <a href="https://github.com/HimitZH/HOJ">HOJ</a> 和{' '}
          <a href="https://github.com/criyle/go-judge">go-judge</a> 开发。
        </footer>
        {notice && (
          <Dialog title={notice.title} close={() => setIndex(-1)}>
            <p>{notice.content}</p>
          </Dialog>
        )}
      </div>
    </Layout>
  );
};
export default Home;
