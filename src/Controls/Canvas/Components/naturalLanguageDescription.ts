import { formatBytes } from '../../../utils/formatBytes';

import { describeBlockText, textOfBlockContent } from '../Sdk/blockDescription';

const stringOf = (value: unknown): string => (typeof value === 'string' ? value : '');

type BlockConfig = Record<string, unknown>;
type DescriptionBuilder = (config: BlockConfig) => string;

const describeRichText = (config: BlockConfig): string =>
  describeBlockText('富文本', textOfBlockContent(config.content));

const describeCodeBlock = (config: BlockConfig): string =>
  describeBlockText('代码块', `${stringOf(config.language)}：${stringOf(config.code)}`);

const describeMermaidBlock = (config: BlockConfig): string =>
  describeBlockText('Mermaid 图表', stringOf(config.code) || '尚未编写图表');

const describeImageBlock = (config: BlockConfig): string => {
  const pathName = stringOf(config.path).split('/').pop();
  return describeBlockText('图片', stringOf(config.alt) || pathName || '尚未选择图片');
};

const describeFileBlock = (config: BlockConfig): string => {
  const content = config.name
    ? `${stringOf(config.name)}${config.mime ? `，${stringOf(config.mime)}` : ''}，${formatBytes(Number(config.size ?? 0))}`
    : '尚未添加文件';
  return describeBlockText('附件', content);
};

const describeLinkBlock = (config: BlockConfig): string => {
  const content = [config.siteName || config.title, config.description, config.url]
    .map(stringOf)
    .filter(Boolean)
    .join('。');
  return describeBlockText('链接', content || '尚未设置网址');
};

const describeTableBlock = (config: BlockConfig): string => {
  const rows = Array.isArray(config.rows) ? config.rows : [];
  const firstRow = Array.isArray(rows[0]) ? rows[0] : undefined;
  const columns = firstRow?.length ?? 2;
  const headers =
    config.header !== false && firstRow ? firstRow.filter(Boolean).map(String).join('、') : '';
  const headerText = headers ? `，列名：${headers}` : '';
  return describeBlockText('表格', `${rows.length} 行，${columns} 列${headerText}`);
};

const describeTaskList = (config: BlockConfig): string => {
  const tasks = Array.isArray(config.tasks)
    ? config.tasks.filter(
        (task): task is Record<string, unknown> =>
          Boolean(task) && typeof task === 'object' && !Array.isArray(task),
      )
    : [];
  const completedCount = tasks.filter((task) => task.done === true).length;
  const pendingTasks = tasks
    .filter((task) => task.done !== true)
    .map((task) => (task.text == null ? '' : String(task.text)))
    .filter(Boolean)
    .join('、');
  const title = config.title ? `${stringOf(config.title)}，` : '';
  const pending = pendingTasks ? `，待办：${pendingTasks}` : '';
  return describeBlockText(
    '任务清单',
    `${title}${tasks.length} 项任务，已完成 ${completedCount} 项${pending}`,
  );
};

const describeTestBench = (config: BlockConfig): string => {
  const content = [
    config.note,
    `计数 ${String(config.counter)}`,
    config.showViewport ? '显示视口信息' : '隐藏视口信息',
  ]
    .filter(Boolean)
    .map(stringOf)
    .join('，');
  return describeBlockText('测试台', content);
};

const DESCRIPTION_BUILDERS: Record<string, DescriptionBuilder> = {
  RichTextEditor: describeRichText,
  EditableCodeBlock: describeCodeBlock,
  MermaidBlock: describeMermaidBlock,
  ImageBlock: describeImageBlock,
  FileBlock: describeFileBlock,
  LinkBlock: describeLinkBlock,
  TableBlock: describeTableBlock,
  TaskListBlock: describeTaskList,
  CanvasTestBench: describeTestBench,
};

export const naturalLanguageDescriptionOf = (component: string, config: BlockConfig): string =>
  DESCRIPTION_BUILDERS[component]?.(config) ?? describeBlockText('内容块', '');
