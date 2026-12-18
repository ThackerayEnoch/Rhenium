import { expect, it } from 'vite-plus/test';
import { renderSafeMarkdown } from '@/features/portal/markdown';
import { isIssueImage, renderIssueMarkdown } from './images';

it('renders feedback images only from the issue category and current draft', () => {
  const draftUrl = 'blob:http://localhost/draft-image';
  const source = [
    '![saved](/api/uploads/issue/saved.png)',
    '![site](/api/uploads/site/other.png)',
    '![draft](' + draftUrl + ')',
    '![unknown](blob:http://localhost/never-staged)',
    '![external](https://example.test/tracker.png)',
    '<img src="/api/uploads/issue/raw.png">',
  ].join('\n');
  const preview = renderSafeMarkdown(source, isIssueImage, (url) => url === draftUrl);
  expect(preview).toContain('src="/api/uploads/issue/saved.png"');
  expect(preview).toContain(`src="${draftUrl}"`);
  expect(preview).not.toContain('never-staged');
  expect(preview).not.toContain('other.png');
  expect(preview).not.toContain('tracker.png');
  expect(preview).not.toContain('<img src="/api/uploads/issue/raw.png">');
  expect(renderIssueMarkdown(source)).not.toContain(draftUrl);
});
