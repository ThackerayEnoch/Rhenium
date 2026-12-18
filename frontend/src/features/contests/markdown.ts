import { renderPortalMarkdown } from '@/features/portal/markdown';

export const renderContestMarkdown = (source: string) => renderPortalMarkdown(source, 'contest');
export const renderClarificationMarkdown = (source: string) => renderPortalMarkdown(source, null);
