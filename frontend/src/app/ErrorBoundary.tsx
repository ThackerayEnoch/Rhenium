import { Component, type ReactNode } from 'react';
export class ErrorBoundary extends Component<{ children: ReactNode }> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  render() {
    if (this.state.failed)
      return (
        <main role="alert" className="mx-auto max-w-xl p-10">
          <h1 className="text-xl font-bold">页面暂时无法显示</h1>
          <p className="my-4">请刷新后重试，或返回首页。</p>
          <a className="underline" href="/">
            返回首页
          </a>
        </main>
      );
    return this.props.children;
  }
}
