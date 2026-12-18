import { config } from 'md-editor-v3';

const renderers = new Map<string, (source: string) => string>();
const indexedRenderers = new Map<string, (source: string) => string>();

config({
  markdownItConfig(parser, { editorId }) {
    const render = renderers.get(editorId) ?? indexedRenderers.get(editorId.replace(/-\d+$/, ''));
    if (!render) return;
    parser.set({ html: false });
    parser.render = render;
  },
});

export function registerMarkdownPreview(id: string, render: (source: string) => string) {
  renderers.set(id, render);
  return () => {
    if (renderers.get(id) === render) renderers.delete(id);
  };
}

export function registerIndexedMarkdownPreview(prefix: string, render: (source: string) => string) {
  indexedRenderers.set(prefix, render);
}
