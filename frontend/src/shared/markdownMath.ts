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

const allowedKatexTags = new Set(['span', 'div', 'svg', 'path', 'line']);
const allowedHtmlContainerAttrs = new Set(['class', 'aria-hidden', 'aria-label', 'role', 'style']);
const allowedSvgAttrs = new Set([
  'xmlns',
  'width',
  'height',
  'viewBox',
  'preserveAspectRatio',
  'style',
  'class',
  'aria-hidden',
]);
const allowedPathAttrs = new Set(['d', 'style', 'class']);
const allowedLineAttrs = new Set(['x1', 'y1', 'x2', 'y2', 'stroke-width', 'style', 'class']);

const safeSvgDimensionValue = /^(?:0|\d+(?:\.\d+)?(?:em|ex|px|rem|%|pt|cm|mm))$/i;
const safeSvgCoordValue = /^(?:0|-?\d+(?:\.\d+)?(?:em|ex|px|rem|%|pt|cm|mm)?)$/i;
const safeViewBoxValue = /^-?\d+(?:\.\d+)?(?:\s+-?\d+(?:\.\d+)?){3}$/;
const safePreserveAspectRatioValue =
  /^(?:none|x(?:Min|Mid|Max)Y(?:Min|Mid|Max)(?:\s+(?:meet|slice))?)$/;
const safeSvgPathData = /^[MmLlHhVvCcSsQqTtAaZz0-9.,+\-\s]+$/;
const svgXmlns = 'http://www.w3.org/2000/svg';

type SvgChildSnapshot =
  | { tag: 'path'; d: string }
  | { tag: 'line'; x1: string; y1: string; x2: string; y2: string; strokeWidth: string | null };

interface SvgGeometrySnapshot {
  width: string;
  height: string;
  viewBox: string | null;
  preserveAspectRatio: string | null;
  children: SvgChildSnapshot[];
}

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
  ALLOWED_TAGS: ['span', 'div', 'svg', 'path', 'line'],
  ALLOWED_ATTR: [
    'class',
    'aria-hidden',
    'aria-label',
    'role',
    'style',
    'xmlns',
    'width',
    'height',
    'viewBox',
    'preserveAspectRatio',
    'd',
    'x1',
    'y1',
    'x2',
    'y2',
    'stroke-width',
  ],
  ALLOW_DATA_ATTR: false,
  ALLOW_ARIA_ATTR: false,
  FORBID_TAGS: [
    'form',
    'input',
    'style',
    'math',
    'iframe',
    'video',
    'audio',
    'script',
    'foreignObject',
    'use',
    'image',
    'a',
    'animate',
    'set',
    'filter',
    'feImage',
    'object',
    'embed',
  ],
  FORBID_ATTR: ['id', 'name', 'onerror', 'onclick', 'onload', 'href', 'xlink:href'],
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

function auditAndExtractKatexGeometry(
  root: ParentNode,
  allowErrorTitle: boolean,
): SvgGeometrySnapshot[] | null {
  const snapshots: SvgGeometrySnapshot[] = [];

  for (const element of root.querySelectorAll('*')) {
    const tag = element.tagName.toLowerCase();
    if (!allowedKatexTags.has(tag)) return null;

    if (tag === 'span' || tag === 'div') {
      const isKatexErrorSpan = tag === 'span' && element.classList.contains('katex-error');
      for (const attr of Array.from(element.attributes)) {
        const attrName = attr.name.toLowerCase();
        if (allowErrorTitle && isKatexErrorSpan && attrName === 'title') continue;
        if (!allowedHtmlContainerAttrs.has(attrName)) return null;
      }
      continue;
    }

    if (tag === 'svg') {
      if (element.parentElement?.closest('svg')) return null;
      if (element.children.length === 0) return null;
      for (const node of Array.from(element.childNodes)) {
        if (node.nodeType === Node.ELEMENT_NODE) continue;
        if (node.nodeType === Node.TEXT_NODE && (node.textContent ?? '').trim() === '') continue;
        return null;
      }
      for (const attr of Array.from(element.attributes)) {
        if (!allowedSvgAttrs.has(attr.name)) return null;
      }

      const xmlns = element.getAttribute('xmlns');
      if (xmlns !== null && xmlns !== svgXmlns) return null;

      const width = element.getAttribute('width')?.trim() ?? '';
      const height = element.getAttribute('height')?.trim() ?? '';
      if (!safeSvgDimensionValue.test(width) || !safeSvgDimensionValue.test(height)) return null;

      const viewBox = element.getAttribute('viewBox');
      if (viewBox !== null && !safeViewBoxValue.test(viewBox.trim())) return null;

      const preserveAspectRatio = element.getAttribute('preserveAspectRatio');
      if (
        preserveAspectRatio !== null &&
        !safePreserveAspectRatioValue.test(preserveAspectRatio.trim())
      ) {
        return null;
      }

      const children: SvgChildSnapshot[] = [];
      for (const child of Array.from(element.children)) {
        const childTag = child.tagName.toLowerCase();
        if (child.children.length > 0) return null;
        if (childTag === 'path') {
          for (const attr of Array.from(child.attributes)) {
            if (!allowedPathAttrs.has(attr.name)) return null;
          }
          const d = child.getAttribute('d')?.trim() ?? '';
          if (!d || !safeSvgPathData.test(d)) return null;
          children.push({ tag: 'path', d });
        } else if (childTag === 'line') {
          for (const attr of Array.from(child.attributes)) {
            if (!allowedLineAttrs.has(attr.name)) return null;
          }
          const x1 = child.getAttribute('x1')?.trim() ?? '';
          const y1 = child.getAttribute('y1')?.trim() ?? '';
          const x2 = child.getAttribute('x2')?.trim() ?? '';
          const y2 = child.getAttribute('y2')?.trim() ?? '';
          if (
            !safeSvgCoordValue.test(x1) ||
            !safeSvgCoordValue.test(y1) ||
            !safeSvgCoordValue.test(x2) ||
            !safeSvgCoordValue.test(y2)
          ) {
            return null;
          }
          const strokeWidth = child.getAttribute('stroke-width');
          if (strokeWidth !== null && !safeSvgCoordValue.test(strokeWidth.trim())) return null;
          children.push({
            tag: 'line',
            x1,
            y1,
            x2,
            y2,
            strokeWidth: strokeWidth === null ? null : strokeWidth.trim(),
          });
        } else {
          return null;
        }
      }

      snapshots.push({
        width,
        height,
        viewBox: viewBox === null ? null : viewBox.trim(),
        preserveAspectRatio: preserveAspectRatio === null ? null : preserveAspectRatio.trim(),
        children,
      });
      continue;
    }

    // <path> and <line> MUST only appear as direct children of <svg>
    if (element.parentElement?.tagName.toLowerCase() !== 'svg') return null;
  }

  return snapshots;
}

function svgSnapshotsEqual(
  left: readonly SvgGeometrySnapshot[],
  right: readonly SvgGeometrySnapshot[],
): boolean {
  if (left.length !== right.length) return false;
  for (let i = 0; i < left.length; i += 1) {
    const a = left[i];
    const b = right[i];
    if (!a || !b) return false;
    if (
      a.width !== b.width ||
      a.height !== b.height ||
      a.viewBox !== b.viewBox ||
      a.preserveAspectRatio !== b.preserveAspectRatio ||
      a.children.length !== b.children.length
    ) {
      return false;
    }
    for (let j = 0; j < a.children.length; j += 1) {
      const ca = a.children[j];
      const cb = b.children[j];
      if (!ca || !cb || ca.tag !== cb.tag) return false;
      if (ca.tag === 'path' && cb.tag === 'path') {
        if (ca.d !== cb.d) return false;
      } else if (ca.tag === 'line' && cb.tag === 'line') {
        if (
          ca.x1 !== cb.x1 ||
          ca.y1 !== cb.y1 ||
          ca.x2 !== cb.x2 ||
          ca.y2 !== cb.y2 ||
          ca.strokeWidth !== cb.strokeWidth
        ) {
          return false;
        }
      }
    }
  }
  return true;
}

export function sanitizeKatexHtmlFragment(
  rawKatexHtml: string,
  rawExpr: string,
  displayMode: boolean,
  blockClassName = 'markdown-math-block',
  sanitizeToFragment: (html: string) => DocumentFragment | null = (html) =>
    DOMPurify.sanitize(html, katexSanitizeConfig),
): string {
  const wrapped = displayMode
    ? `<div class="${blockClassName}" role="img" aria-label="数学公式">${rawKatexHtml}</div>`
    : rawKatexHtml;

  // Stage 1: Inert pre-sanitization DOM audit (never executes scripts/handlers) & ordered geometry snapshot.
  // Rejects any disallowed tag, disallowed attribute (e.g. onload/href), or missing required geometric field
  // BEFORE DOMPurify could strip them and hide the violation.
  const preDoc = new DOMParser().parseFromString(wrapped, 'text/html');
  const preGeometry = auditAndExtractKatexGeometry(preDoc.body, true);
  if (preGeometry === null) {
    return renderFallbackMath(rawExpr, displayMode, blockClassName);
  }

  // Stage 2: KaTeX-only DOMPurify pass
  const fragment = sanitizeToFragment(wrapped);
  if (!fragment) return renderFallbackMath(rawExpr, displayMode, blockClassName);

  // Stage 3: Declaration-level CSS filtering (preserve HTML typography, block dangerous CSS)
  for (const element of fragment.querySelectorAll('[style]')) {
    const rawStyle = element.getAttribute('style') ?? '';
    const cleaned = sanitizeKatexStyleAttribute(rawStyle);
    if (cleaned) {
      element.setAttribute('style', cleaned);
    } else {
      element.removeAttribute('style');
    }
  }

  // Stage 4: Re-extract post-sanitization geometry snapshot and require exact ordered match
  const postGeometry = auditAndExtractKatexGeometry(fragment, false);
  if (postGeometry === null || !svgSnapshotsEqual(preGeometry, postGeometry)) {
    return renderFallbackMath(rawExpr, displayMode, blockClassName);
  }

  const template = document.createElement('template');
  template.content.append(fragment);
  return template.innerHTML;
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

  return sanitizeKatexHtmlFragment(rawKatexHtml, rawExpr, displayMode, blockClassName);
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
