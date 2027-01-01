import { config } from 'md-editor-v3';

const renderers = new Map<string, (source: string) => string>();
const indexedRenderers = new Map<string, (source: string) => string>();

const nativeScreenfull = {
  get isEnabled() {
    return typeof document !== 'undefined' && Boolean(document.fullscreenEnabled);
  },
  get isFullscreen() {
    return typeof document !== 'undefined' && Boolean(document.fullscreenElement);
  },
  request() {
    return document.documentElement?.requestFullscreen?.();
  },
  exit() {
    return document.exitFullscreen?.();
  },
  on(event: string, callback: EventListener) {
    if (event === 'change' && typeof document !== 'undefined') {
      document.addEventListener('fullscreenchange', callback);
    }
  },
  off(event: string, callback: EventListener) {
    if (event === 'change' && typeof document !== 'undefined') {
      document.removeEventListener('fullscreenchange', callback);
    }
  },
};

config({
  editorExtensions: {
    screenfull: {
      instance: nativeScreenfull,
    },
  },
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
