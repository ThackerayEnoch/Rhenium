import Prism from 'prismjs';
import 'prismjs/components/prism-c';
import 'prismjs/components/prism-cpp';
import 'prismjs/components/prism-java';
import 'prismjs/components/prism-python';
import 'prismjs/components/prism-go';
import 'prismjs/components/prism-rust';
import 'prismjs/plugins/line-numbers/prism-line-numbers';
import 'prismjs/plugins/toolbar/prism-toolbar';
import 'prismjs/plugins/show-language/prism-show-language';
import 'prismjs/plugins/copy-to-clipboard/prism-copy-to-clipboard';
import 'prismjs/plugins/inline-color/prism-inline-color';
import 'prismjs/themes/prism-okaidia.css';
import 'prismjs/plugins/line-numbers/prism-line-numbers.css';
import 'prismjs/plugins/toolbar/prism-toolbar.css';
import 'prismjs/plugins/inline-color/prism-inline-color.css';

Prism.manual = true;

export function prismLanguage(language: string) {
  if (language.startsWith('C++')) return 'cpp';
  if (language === 'C' || language.startsWith('C ')) return 'c';
  if (language.startsWith('Python')) return 'python';
  if (language.startsWith('Java')) return 'java';
  if (language === 'Rust') return 'rust';
  if (language === 'Go') return 'go';
  return 'none';
}

export function highlight(code: HTMLElement, text: string, language: string) {
  code.textContent = text;
  const pre = code.parentElement;
  if (pre?.parentElement?.classList.contains('code-toolbar')) {
    // Restore the Vue-managed pre before rebuilding Prism's generated toolbar.
    pre.parentElement.replaceWith(pre);
  }
  code.className = `line-numbers language-${language}`;
  Prism.highlightElement(code);
}
