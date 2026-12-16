import { useState } from 'react';
import { Page } from '@/theme/ThemeHost';
import { useCatalog } from './catalog';

const notices = [
  {
    title: '关于程序设计课程在线评测系统的使用说明',
    date: '2026-12-10 09:30:00',
    content: '从题目列表选择一道题，阅读输入输出说明和样例，再选择语言提交代码。',
  },
  {
    title: '第十二周程序设计练习安排',
    date: '2026-12-07 12:00:00',
    content: '本周练习以字符串处理和排序为主。可在题库中选择对应标签。',
  },
];
export default function Preview({ id }: { id: 'Home' | 'Login' | 'Problems' | 'AdminProblems' }) {
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const catalog = useCatalog(id === 'AdminProblems');
  if (id === 'Home') return <Page id="Home" model={{ notices }} />;
  if (id === 'Login')
    return <Page id="Login" model={{ username, setUsername, password, setPassword }} />;
  return <Page id={id} model={catalog} />;
}
