import { expect, it } from 'vite-plus/test';
import { normalizeAppBasePrefix, normalizeAppBaseUrl, stripAppBase, withAppBase } from './appBase';

it('normalizes root and subpath base URLs', () => {
  expect(normalizeAppBasePrefix(undefined)).toBe('');
  expect(normalizeAppBasePrefix('/')).toBe('');
  expect(normalizeAppBasePrefix('./')).toBe('');
  expect(normalizeAppBasePrefix('/app')).toBe('/app');
  expect(normalizeAppBasePrefix('/app/')).toBe('/app');
  expect(normalizeAppBasePrefix('app/nested///')).toBe('/app/nested');

  expect(normalizeAppBaseUrl('/')).toBe('/');
  expect(normalizeAppBaseUrl('/app')).toBe('/app/');
  expect(normalizeAppBaseUrl('/app/')).toBe('/app/');
});

it('prefixes site-root paths without altering external or already-prefixed URLs', () => {
  expect(withAppBase('/api/uploads/avatar/a.png', '')).toBe('/api/uploads/avatar/a.png');
  expect(withAppBase('/api/uploads/avatar/a.png', '/app')).toBe('/app/api/uploads/avatar/a.png');
  expect(withAppBase('/app/api/uploads/avatar/a.png', '/app')).toBe(
    '/app/api/uploads/avatar/a.png',
  );
  expect(withAppBase('/health', '/app')).toBe('/app/health');
  expect(withAppBase('https://cdn.example.com/banner.png', '/app')).toBe(
    'https://cdn.example.com/banner.png',
  );
  expect(withAppBase('//cdn.example.com/banner.png', '/app')).toBe('//cdn.example.com/banner.png');
  expect(withAppBase('blob:https://oj.example/123', '/app')).toBe('blob:https://oj.example/123');
});

it('strips mount prefix cleanly from API pathnames', () => {
  expect(stripAppBase('/api/users/me', '')).toBe('/api/users/me');
  expect(stripAppBase('/app/api/users/me', '/app')).toBe('/api/users/me');
  expect(stripAppBase('/app', '/app')).toBe('/');
  expect(stripAppBase('/app-other/api/users/me', '/app')).toBe('/app-other/api/users/me');
  expect(stripAppBase('/api/users/me', '/app')).toBe('/api/users/me');
});
