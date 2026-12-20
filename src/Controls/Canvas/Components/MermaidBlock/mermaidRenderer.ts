type MermaidApi = (typeof import('mermaid'))['default'];

const MAX_CACHE_ENTRIES = 32;

let mermaidPromise: Promise<MermaidApi> | null = null;
let isInitialized = false;
let nextRenderId = 0;

const svgCache = new Map<string, string>();
const pendingRenders = new Map<string, Promise<string>>();
let renderQueue: Promise<void> = Promise.resolve();

const loadMermaid = (): Promise<MermaidApi> => {
  mermaidPromise ??= import('mermaid').then((module) => module.default);
  return mermaidPromise;
};

const ensureInitialized = async (): Promise<MermaidApi> => {
  const mermaid = await loadMermaid();
  if (!isInitialized) {
    mermaid.initialize({
      startOnLoad: false,
      securityLevel: 'strict',
      theme: 'default',
      // 手绘风格：rough.js 描边；固定 seed 让同一份源码视觉稳定。
      look: 'handDrawn',
      handDrawnSeed: 1,
      // HTML 标签生成 foreignObject，会污染 PNG 导出使用的 canvas。
      htmlLabels: false,
    });
    isInitialized = true;
  }
  return mermaid;
};

const enqueueRender = <T>(task: () => Promise<T>): Promise<T> => {
  const run = renderQueue.then(task, task);
  renderQueue = run.then(
    () => undefined,
    () => undefined,
  );
  return run;
};

const setSvgAttribute = (tag: string, name: string, value: string): string => {
  const attrRe = new RegExp(`(\\s)${name}\\s*=\\s*["'][^"']*["']`, 'i');
  if (attrRe.test(tag)) return tag.replace(attrRe, `$1${name}="${value}"`);
  return tag.replace(/<svg\b/i, `<svg ${name}="${value}"`);
};

const normalizeSvgSize = (svgText: string): string => {
  if (!/^\s*<svg\b/i.test(svgText)) throw new Error('Mermaid 图表缺少有效的 viewBox');
  const openTagMatch = svgText.match(/<svg\b[^>]*>/i);
  if (!openTagMatch) throw new Error('Mermaid 图表缺少有效的 viewBox');
  const openTag = openTagMatch[0];
  const viewBoxMatch = openTag.match(/\bviewBox\s*=\s*["']([^"']+)["']/i);
  const parts = viewBoxMatch?.[1]
    .trim()
    .split(/[,\s]+/)
    .map(Number);
  const width = parts?.[2];
  const height = parts?.[3];
  if (
    typeof width !== 'number' ||
    typeof height !== 'number' ||
    !Number.isFinite(width) ||
    !Number.isFinite(height) ||
    width <= 0 ||
    height <= 0
  )
    throw new Error('Mermaid 图表缺少有效的 viewBox');

  let nextOpenTag = setSvgAttribute(openTag, 'width', String(width));
  nextOpenTag = setSvgAttribute(nextOpenTag, 'height', String(height));
  return svgText.replace(openTag, () => nextOpenTag);
};

const rewriteSvgId = (svg: string): string => {
  const match = svg.match(/<svg\b[^>]*?\bid\s*=\s*["']([^"']+)["']/i);
  if (!match) return svg;
  const oldId = match[1];
  const newId = `sketile-mermaid-${++nextRenderId}`;
  return oldId === newId ? svg : svg.split(oldId).join(newId);
};

const cacheGet = (source: string): string | undefined => {
  const cached = svgCache.get(source);
  if (cached === undefined) return undefined;
  svgCache.delete(source);
  svgCache.set(source, cached);
  return cached;
};

const cacheSet = (source: string, svg: string) => {
  svgCache.delete(source);
  svgCache.set(source, svg);
  while (svgCache.size > MAX_CACHE_ENTRIES) {
    const oldest = svgCache.keys().next().value;
    if (oldest === undefined) break;
    svgCache.delete(oldest);
  }
};

const renderSource = (source: string): Promise<string> => {
  const pending = pendingRenders.get(source);
  if (pending) return pending;

  const task = enqueueRender(async () => {
    const mermaid = await ensureInitialized();
    const id = `sketile-mermaid-${++nextRenderId}`;
    const { svg } = await mermaid.render(id, source);
    const normalized = normalizeSvgSize(svg);
    cacheSet(source, normalized);
    return normalized;
  }).finally(() => {
    pendingRenders.delete(source);
  });

  pendingRenders.set(source, task);
  return task;
};

export const renderMermaid = async (source: string): Promise<string> => {
  const cached = cacheGet(source);
  if (cached !== undefined) return rewriteSvgId(cached);

  const svg = await renderSource(source);
  return rewriteSvgId(svg);
};

export const peekMermaidSvg = (source: string): string | null => {
  const cached = cacheGet(source);
  return cached === undefined ? null : rewriteSvgId(cached);
};
