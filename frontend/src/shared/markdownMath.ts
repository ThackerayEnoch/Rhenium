import DOMPurify from 'dompurify';
import katex from 'katex';
import type MarkdownIt from 'markdown-it';
import 'katex/dist/katex.min.css';

export interface MarkdownMathEnv {
  mathSlots?: (string | undefined)[];
}

const katexRenderOptions = {
  output: 'html' as const,
  strict: 'ignore' as const,
  throwOnError: false,
  trust: false,
  maxExpand: 1000,
  maxSize: 10,
};

const forbiddenMathGraphicTagPattern = /<(?:svg|math)\b/i;

const allowedKatexStyleProps = new Set([
  'height',
  'width',
  'min-width',
  'top',
  'bottom',
  'left',
  'right',
  'margin-top',
  'margin-right',
  'margin-bottom',
  'margin-left',
  'padding-top',
  'padding-right',
  'padding-bottom',
  'padding-left',
  'vertical-align',
  'border-bottom-width',
  'border-top-width',
  'color',
  'background-color',
  'font-size',
  'position',
]);

const safeLengthOrAlignValue =
  /^(?:0|-?\d+(?:\.\d+)?(?:em|ex|px|rem|%|pt|cm|mm)|baseline|middle|top|bottom|text-top|text-bottom|sub|super|auto)$/i;

const safeColorValue =
  /^(?:#[0-9a-f]{3,8}|[a-z]{3,24}|rgb\(\s*\d{1,3}\s*,\s*\d{1,3}\s*,\s*\d{1,3}\s*\))$/i;

const dangerousCssPattern = /url\s*\(|expression\s*\(|var\s*\(|calc\s*\(|@import|\/\*|\\|["';{}]/i;

const katexSanitizeConfig = {
  ALLOWED_TAGS: ['span', 'div'],
  ALLOWED_ATTR: ['class', 'aria-hidden', 'aria-label', 'role', 'style'],
  ALLOW_DATA_ATTR: false,
  ALLOW_ARIA_ATTR: false,
  FORBID_TAGS: ['form', 'input', 'style', 'svg', 'math', 'iframe', 'video', 'audio'],
  FORBID_ATTR: ['id', 'name', 'onerror', 'onclick'],
  RETURN_DOM_FRAGMENT: true as const,
};

function escapeHtml(value: string): string {
  return value
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

function endsWithUnescapedDoubleDollar(text: string): boolean {
  if (!text.endsWith('$$')) return false;
  let backslashes = 0;
  for (let i = text.length - 3; i >= 0 && text.charCodeAt(i) === 0x5c; i -= 1) {
    backslashes += 1;
  }
  return backslashes % 2 === 0;
}

function isFenceOpenerLine(rawLine: string, indent: number): boolean {
  if (indent >= 4) return false;
  return /^`{3,}[^`]*$/.test(rawLine) || /^~{3,}/.test(rawLine);
}

function isStandaloneSingleLineDisplayMath(trimmedLine: string): boolean {
  if (!trimmedLine.startsWith('$$') || trimmedLine.length <= 2) return false;
  if (!endsWithUnescapedDoubleDollar(trimmedLine)) return false;
  return trimmedLine.slice(2, -2).trim().length > 0;
}

function isAllowedKatexStyleDeclaration(prop: string, value: string): boolean {
  if (!allowedKatexStyleProps.has(prop)) return false;
  if (!value || dangerousCssPattern.test(value)) return false;
  if (prop === 'position') return /^relative$/i.test(value);
  if (prop === 'color' || prop === 'background-color') return safeColorValue.test(value);
  return safeLengthOrAlignValue.test(value);
}

function sanitizeKatexStyleAttribute(rawStyle: string): string {
  const kept: string[] = [];
  for (const declaration of rawStyle.split(';')) {
    const colon = declaration.indexOf(':');
    if (colon <= 0) continue;
    const prop = declaration.slice(0, colon).trim().toLowerCase();
    const value = declaration.slice(colon + 1).trim();
    if (isAllowedKatexStyleDeclaration(prop, value)) {
      kept.push(`${prop}:${value}`);
    }
  }
  return kept.join(';');
}

function renderFallbackMath(rawExpr: string, displayMode: boolean, blockClassName: string): string {
  if (displayMode) {
    return `<div class="${blockClassName} math-fallback">${escapeHtml(`$$${rawExpr}$$`)}</div>`;
  }
  return `<span class="math-fallback">${escapeHtml(`$${rawExpr}$`)}</span>`;
}

export function renderSanitizedKatex(
  rawExpr: string,
  displayMode: boolean,
  blockClassName = 'markdown-math-block',
): string {
  const rawKatexHtml = katex.renderToString(rawExpr, {
    ...katexRenderOptions,
    displayMode,
  });

  // Preserve mathematical truth under zero-SVG/zero-MathML policy:
  // if KaTeX relies on <svg> or <math> (e.g. \sqrt{x}), degrade the entire formula
  // to escaped plain text with original delimiters instead of silently stripping symbols.
  if (forbiddenMathGraphicTagPattern.test(rawKatexHtml)) {
    return renderFallbackMath(rawExpr, displayMode, blockClassName);
  }

  const wrapped = displayMode
    ? `<div class="${blockClassName}" role="img" aria-label="数学公式">${rawKatexHtml}</div>`
    : rawKatexHtml;

  const fragment = DOMPurify.sanitize(wrapped, katexSanitizeConfig);
  if (!fragment) return renderFallbackMath(rawExpr, displayMode, blockClassName);

  for (const element of fragment.querySelectorAll('[style]')) {
    const rawStyle = element.getAttribute('style') ?? '';
    const cleaned = sanitizeKatexStyleAttribute(rawStyle);
    if (cleaned) {
      element.setAttribute('style', cleaned);
    } else {
      element.removeAttribute('style');
    }
  }

  const template = document.createElement('template');
  template.content.append(fragment);
  return template.innerHTML;
}

export function registerMathRules(
  markdown: MarkdownIt,
  options?: { blockClassName?: string },
): void {
  const blockClassName = options?.blockClassName ?? 'markdown-math-block';

  markdown.inline.ruler.after('escape', 'math_inline', (state, silent) => {
    const src = state.src;
    const start = state.pos;
    const max = state.posMax;

    if (src.charCodeAt(start) !== 0x24) return false;
    // Reject $$ opener and never match starting from the second $ of $$
    if (start + 1 >= max || src.charCodeAt(start + 1) === 0x24) return false;
    if (start > 0 && src.charCodeAt(start - 1) === 0x24) return false;
    // Opening $ must not be followed by whitespace
    if (/\s/.test(src[start + 1] ?? '')) return false;

    let pos = start + 1;
    while (pos < max) {
      const code = src.charCodeAt(pos);
      if (code === 0x0a || code === 0x0d) return false;
      if (code === 0x5c) {
        if (pos + 1 >= max) return false;
        const nextChar = src.charCodeAt(pos + 1);
        // Never allow trailing backslash before LF/CR to jump across a line break
        if (nextChar === 0x0a || nextChar === 0x0d) return false;
        pos += 2;
        continue;
      }
      if (code === 0x24) {
        if (pos + 1 < max && src.charCodeAt(pos + 1) === 0x24) return false;
        if (pos <= start + 1 || /\s/.test(src[pos - 1] ?? '')) return false;
        // Avoid currency false positives such as "$5 and $10"
        if (pos + 1 < max) {
          const nextCode = src.charCodeAt(pos + 1);
          if (nextCode >= 0x30 && nextCode <= 0x39) return false;
        }
        if (!silent) {
          const token = state.push('math_inline', 'span', 0);
          token.content = src.slice(start + 1, pos);
        }
        state.pos = pos + 1;
        return true;
      }
      pos += 1;
    }

    return false;
  });

  markdown.block.ruler.after(
    'fence',
    'math_block',
    (state, startLine, endLine, silent) => {
      const startIndent = (state.sCount[startLine] ?? 0) - state.blkIndent;
      if (startIndent >= 4) return false;

      const startPos = (state.bMarks[startLine] ?? 0) + (state.tShift[startLine] ?? 0);
      const startMax = state.eMarks[startLine] ?? startPos;
      if (startPos + 2 > startMax || state.src.slice(startPos, startPos + 2) !== '$$') {
        return false;
      }

      const firstRest = state.src.slice(startPos + 2, startMax);
      const trimmedFirst = firstRest.trim();

      // Single-line display math: $$expr$$
      if (endsWithUnescapedDoubleDollar(trimmedFirst)) {
        const expr = trimmedFirst.slice(0, -2).trim();
        if (!expr) return false;
        if (silent) return true;

        const token = state.push('math_block', 'div', 0);
        token.block = true;
        token.content = expr;
        token.map = [startLine, startLine + 1];
        state.line = startLine + 1;
        return true;
      }

      // Multi-line display math: scan for valid closing $$ before committing.
      // Abort before swallowing a fenced code block opener or a standalone single-line $$expr$$ block.
      let closeLine = -1;
      let closingPrefix = '';
      for (let line = startLine + 1; line < endLine; line += 1) {
        const lineStart = (state.bMarks[line] ?? 0) + (state.tShift[line] ?? 0);
        const lineMax = state.eMarks[line] ?? lineStart;
        const lineIndent = (state.sCount[line] ?? 0) - state.blkIndent;
        if (lineStart < lineMax && lineIndent < 0) {
          break;
        }
        const rawLine = state.src.slice(lineStart, lineMax);
        const trimmedLine = rawLine.trimEnd();
        if (isFenceOpenerLine(rawLine, lineIndent)) {
          break;
        }
        if (isStandaloneSingleLineDisplayMath(trimmedLine.trimStart())) {
          break;
        }
        if (endsWithUnescapedDoubleDollar(trimmedLine)) {
          closeLine = line;
          closingPrefix = trimmedLine.slice(0, -2);
          break;
        }
      }

      if (closeLine < 0) return false;

      const parts: string[] = [];
      if (firstRest.trim()) parts.push(firstRest.trim());
      for (let line = startLine + 1; line < closeLine; line += 1) {
        const lineStart = (state.bMarks[line] ?? 0) + (state.tShift[line] ?? 0);
        const lineMax = state.eMarks[line] ?? lineStart;
        parts.push(state.src.slice(lineStart, lineMax));
      }
      if (closingPrefix.trim()) parts.push(closingPrefix.trim());

      const expr = parts.join('\n').trim();
      if (!expr) return false;
      if (silent) return true;

      const token = state.push('math_block', 'div', 0);
      token.block = true;
      token.content = expr;
      token.map = [startLine, closeLine + 1];
      state.line = closeLine + 1;
      return true;
    },
    { alt: ['paragraph', 'reference', 'blockquote', 'list'] },
  );

  markdown.renderer.rules.math_inline = (tokens, index, _options, env: MarkdownMathEnv) => {
    const rawExpr = tokens[index]?.content ?? '';
    const html = renderSanitizedKatex(rawExpr, false, blockClassName);
    if (!env.mathSlots) env.mathSlots = [];
    const slotIndex = env.mathSlots.push(html) - 1;
    return `<span data-math-slot="${slotIndex}"></span>`;
  };

  markdown.renderer.rules.math_block = (tokens, index, _options, env: MarkdownMathEnv) => {
    const rawExpr = tokens[index]?.content ?? '';
    const html = renderSanitizedKatex(rawExpr, true, blockClassName);
    if (!env.mathSlots) env.mathSlots = [];
    const slotIndex = env.mathSlots.push(html) - 1;
    return `<div data-math-slot="${slotIndex}"></div>\n`;
  };
}

export function restoreMathSlots(
  fragment: DocumentFragment,
  mathSlots: (string | undefined)[],
): void {
  for (const placeholder of fragment.querySelectorAll('[data-math-slot]')) {
    const indexAttr = placeholder.getAttribute('data-math-slot');
    placeholder.removeAttribute('data-math-slot');
    const validTag = placeholder.tagName === 'SPAN' || placeholder.tagName === 'DIV';
    if (!validTag || placeholder.childNodes.length !== 0 || indexAttr === null) {
      continue;
    }
    const slotIndex = Number(indexAttr);
    const html = Number.isInteger(slotIndex) ? mathSlots[slotIndex] : undefined;
    if (!html) {
      placeholder.remove();
      continue;
    }
    mathSlots[slotIndex] = undefined;
    const slotTemplate = document.createElement('template');
    slotTemplate.innerHTML = html;
    placeholder.replaceWith(slotTemplate.content);
  }
}
