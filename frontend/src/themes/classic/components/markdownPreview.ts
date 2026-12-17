import { config } from 'md-editor-v3';

const renderers = new Map<string, (source: string) => string>();

config({
  markdownItConfig(parser, { editorId }) {
    const render = renderers.get(editorId);
    if (!render) return;
    parser.set({ html: false });
    parser.render = render;
  },
});

export function registerMarkdownPreview(id: string, render: (source: string) => string) {
  renderers.set(id, render);
}
