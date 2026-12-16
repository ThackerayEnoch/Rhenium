import { afterEach, describe, expect, it } from 'vite-plus/test';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { MemoryRouter, useLocation } from 'react-router';
import { QueryClient, QueryClientProvider, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { ThemeProvider, Page, useAppearance } from './theme/ThemeHost';
import type { Theme, View } from './theme/pages';
import { classic } from './themes/classic/registry';
import { paths } from './app/routes';

const Alternate: View<'Login'> = ({ model }) => <h1>测试主题 {model.username}</h1>;
const alternate: Theme = {
  ...classic,
  id: 'test',
  name: '测试',
  pages: { ...classic.pages, Login: async () => ({ default: Alternate }) },
};
const broken: Theme = {
  ...classic,
  id: 'broken',
  pages: {
    ...classic.pages,
    Login: async () => {
      throw new Error('module unavailable');
    },
  },
};
function Harness() {
  const { select } = useAppearance();
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const location = useLocation();
  const client = useQueryClient();
  return (
    <>
      <output>
        {location.pathname + location.search} {client.getQueryData<string>(['marker'])}
      </output>
      <button onClick={() => select(alternate)}>切换</button>
      <button onClick={() => select(broken)}>失败</button>
      <button onClick={() => select(classic)}>还原</button>
      <Page id="Login" model={{ username, setUsername, password, setPassword }} />
    </>
  );
}
function setup() {
  const client = new QueryClient();
  client.setQueryData(['marker'], '原缓存');
  render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={['/login?next=1']}>
        <ThemeProvider catalog={[classic, alternate, broken]}>
          <Harness />
        </ThemeProvider>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}
afterEach(() => {
  cleanup();
  localStorage.clear();
});
describe('theme registration and switching', () => {
  it('has one classic loader per route', () => {
    expect(Object.keys(classic.pages).sort()).toEqual(Object.keys(paths).sort());
  });
  it('retains the route, cache and shared input across a round trip', async () => {
    setup();
    fireEvent.change(await screen.findByLabelText('用户名'), { target: { value: '示例' } });
    fireEvent.click(screen.getByText('切换'));
    await screen.findByText('测试主题 示例');
    expect(localStorage.getItem('oj.theme')).toBe('test');
    expect(screen.getByText('/login?next=1 原缓存')).toBeTruthy();
    fireEvent.click(screen.getByText('还原'));
    await screen.findByDisplayValue('示例');
    expect(localStorage.getItem('oj.theme')).toBe('classic');
  });
  it('retains the committed view and preference on load failure', async () => {
    localStorage.setItem('oj.theme', 'test');
    setup();
    const heading = await screen.findByRole('heading');
    fireEvent.click(screen.getByText('失败'));
    await screen.findByRole('alert');
    expect(screen.getByRole('heading')).toBe(heading);
    expect(localStorage.getItem('oj.theme')).toBe('test');
  });
});
