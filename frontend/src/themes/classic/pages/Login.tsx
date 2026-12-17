import { useState } from 'react';
import { CircleHelp, Eye, EyeOff, LockKeyhole, UserRound } from 'lucide-react';
import type { View } from '@/theme/pages';
import { Layout } from '../Layout';
import { Button, Dialog, InputGroup, icon } from '../Controls';
const addon = 'size-classic-control border-r border-classic-control p-2.5 text-classic-addon';
const Login: View<'Login'> = ({ model }) => {
  const [help, setHelp] = useState(false);
  const [show, setShow] = useState(false);
  return (
    <Layout auth>
      <section className="login grid w-full max-w-[392px] gap-3.5 overflow-hidden rounded-classic-panel bg-classic-soft p-classic-section text-center shadow-classic-card">
        <h1>欢迎来到 UJNOJ!</h1>
        <p className="my-classic-unit flex items-center justify-center gap-classic-unit text-classic-small leading-[17.5px]">
          登录以继续{' '}
          <button
            className="flex h-[18px] w-3.5 items-center text-[#ef4444]"
            aria-label="登录帮助"
            onClick={() => setHelp(true)}
          >
            <CircleHelp />
          </button>
        </p>
        <InputGroup
          leading={<UserRound className={addon} />}
          id="username"
          name="username"
          spellCheck={false}
          autoComplete="off"
          placeholder="用户名（学号）"
          aria-label="用户名"
          value={model.username}
          onChange={(e) => model.setUsername(e.target.value)}
        />
        <InputGroup
          leading={<LockKeyhole className={addon} />}
          name="preview-password"
          value={model.password}
          onChange={(e) => model.setPassword(e.target.value)}
          placeholder="密码"
          aria-label="密码"
          type={show ? 'text' : 'password'}
          autoComplete="off"
          trailing={
            <button
              className={icon}
              aria-label={show ? '隐藏密码' : '显示密码'}
              onClick={() => setShow(!show)}
            >
              {show ? <EyeOff /> : <Eye />}
            </button>
          }
        />
        <Button className="w-full" onClick={() => setHelp(true)}>
          登录
        </Button>
        <small className="-mt-classic-unit rounded-classic bg-classic-canvas py-[9px] text-classic-small text-classic-subtle">
          仅供布局预览，请勿输入真实账号或密码。
        </small>
        {help && (
          <Dialog title="登录说明" close={() => setHelp(false)}>
            <p>当前为开发预览，表单不会提交。正式登录功能将在下一批接入。</p>
          </Dialog>
        )}
      </section>
    </Layout>
  );
};
export default Login;
