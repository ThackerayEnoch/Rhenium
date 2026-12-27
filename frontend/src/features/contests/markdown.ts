import { renderPortalMarkdown, renderSafeMarkdown } from '@/features/portal/markdown';

export function isContestImage(src: string): boolean {
  return (
    /^\/api\/uploads\/contest\/[A-Za-z0-9._-]+$/.test(src) &&
    src.startsWith('/api/uploads/contest/') &&
    !src.includes('..')
  );
}

export const renderContestMarkdown = (source: string) => renderPortalMarkdown(source, 'contest');
export const renderClarificationMarkdown = (
  source: string,
  localImage?: (src: string) => boolean,
) => renderSafeMarkdown(source, isContestImage, localImage);
