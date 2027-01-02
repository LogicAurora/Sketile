import type {
  NoteFileLocation,
  NoteGraph,
  NoteGraphEdge,
  NoteGraphNode,
} from '../fileOperations/types';

export interface NoteGraphSource {
  location: NoteFileLocation;
  fileName: string;
  title: string;
  updatedAt: number;
  content: string;
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  Boolean(value && typeof value === 'object' && !Array.isArray(value));

const targetKeyOfLocation = (location: NoteFileLocation): string | null => {
  if (location.kind === 'draft') return null;
  if (location.kind === 'externalFile') return JSON.stringify(['external', location.filePath]);
  return JSON.stringify([
    'workspace',
    location.workspace.kind === 'custom' ? location.workspace.dir : '',
    location.fileName,
  ]);
};

const targetKeyOfMention = (raw: unknown): string | null => {
  if (typeof raw !== 'string') return null;
  let target: unknown;
  try {
    target = JSON.parse(raw);
  } catch {
    return null;
  }
  if (!isRecord(target)) return null;
  if (typeof target.filePath === 'string' && target.filePath) {
    return JSON.stringify(['external', target.filePath]);
  }
  if (typeof target.fileName !== 'string' || !target.fileName) return null;
  const dir = typeof target.dir === 'string' ? target.dir : '';
  return JSON.stringify(['workspace', dir, target.fileName]);
};

const mentionTargetsOf = (block: unknown): Set<string> => {
  const targets = new Set<string>();
  const pending = [block];
  while (pending.length) {
    const current = pending.pop();
    if (Array.isArray(current)) {
      pending.push(...current);
      continue;
    }
    if (!isRecord(current)) continue;
    const attrs = current.attrs;
    if (current.type === 'mention' && isRecord(attrs) && attrs.kind === 'note') {
      const targetKey = targetKeyOfMention(attrs.target);
      if (targetKey) targets.add(targetKey);
    }
    pending.push(...Object.values(current));
  }
  return targets;
};

const canvasItemsOf = (source: NoteGraphSource): unknown[] => {
  if (!source.content.trim()) return [];
  try {
    const canvas: unknown = JSON.parse(source.content);
    if (Array.isArray(canvas)) return canvas;
    return isRecord(canvas) && Array.isArray(canvas.items) ? canvas.items : [];
  } catch (error) {
    console.warn(`星图跳过无法解析的笔记正文：${source.fileName}`, error);
    return [];
  }
};

export function buildNoteGraph(sources: NoteGraphSource[]): NoteGraph {
  const nodes: NoteGraphNode[] = [];
  const idByTarget = new Map<string, string>();
  const uniqueSources = new Map<string, NoteGraphSource>();
  for (const source of sources) {
    const id = JSON.stringify(source.location);
    if (uniqueSources.has(id)) continue;
    uniqueSources.set(id, source);
    const targetKey = targetKeyOfLocation(source.location);
    if (targetKey) idByTarget.set(targetKey, id);
    nodes.push({
      id,
      fileName: source.fileName,
      title: source.title || source.fileName,
      location: source.location,
      updatedAt: source.updatedAt,
    });
  }

  const counts = new Map<string, NoteGraphEdge>();
  for (const [sourceId, source] of uniqueSources) {
    for (const item of canvasItemsOf(source)) {
      const config = isRecord(item) ? item.config : null;
      for (const targetKey of mentionTargetsOf(config)) {
        const targetId = idByTarget.get(targetKey);
        if (!targetId) continue;
        const edgeKey = JSON.stringify([sourceId, targetId]);
        const edge = counts.get(edgeKey);
        if (edge) edge.mentionCount += 1;
        else counts.set(edgeKey, { source: sourceId, target: targetId, mentionCount: 1 });
      }
    }
  }
  nodes.sort((left, right) => left.title.localeCompare(right.title, 'zh-CN'));
  const edges = [...counts.values()].sort((left, right) =>
    `${left.source}\u0000${left.target}`.localeCompare(`${right.source}\u0000${right.target}`),
  );
  return { nodes, edges };
}
