const DESCRIPTION_LIMIT = 180;

export const describeBlockText = (title: string, content: string): string => {
  const normalized = content.replace(/\s+/g, ' ').trim();
  if (!normalized) return title;
  const excerpt =
    normalized.length > DESCRIPTION_LIMIT
      ? `${normalized.slice(0, DESCRIPTION_LIMIT)}…`
      : normalized;
  return `${title}：${excerpt}`;
};

export const textOfBlockContent = (content: unknown): string => {
  if (Array.isArray(content)) return content.map(textOfBlockContent).join(' ');
  if (!content || typeof content !== 'object') return '';

  const node = content as { type?: unknown; text?: unknown; content?: unknown };
  if (node.type === 'text') return typeof node.text === 'string' ? node.text : '';
  return textOfBlockContent(node.content);
};
