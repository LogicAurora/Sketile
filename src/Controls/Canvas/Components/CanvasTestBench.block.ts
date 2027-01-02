import { mdiFlaskOutline } from '@mdi/js';

import { defineBlock } from '../Sdk/defineBlock.ts';
import { describeBlockText } from '../Sdk/blockDescription.ts';
import type { TestBenchConfig } from '../Registry/canvasComponents.ts';
import { TEST_BENCH_CONSTRAINTS } from '../Registry/componentConstraints.ts';

export default defineBlock<TestBenchConfig>({
  key: 'CanvasTestBench',
  title: '测试台',
  description: '开发调试用的测试块',
  naturalLanguageDescriptionOf: (config) =>
    describeBlockText(
      '测试台',
      [config.note, `计数 ${config.counter}`, config.showViewport ? '显示视口信息' : '隐藏视口信息']
        .filter(Boolean)
        .join('，'),
    ),
  icon: mdiFlaskOutline,
  addId: 'add-test',
  // 调试用块，排在全部正式块之后
  order: 90,
  devOnly: true,
  constraints: TEST_BENCH_CONSTRAINTS,
  defaultConfig: () => ({ counter: 0, note: '', showViewport: true }),
  defaultSize: { w: 420, h: 360 },
  statusHintOf: (config) => (config.note ? `备注：${config.note}` : '开发调试用'),
  // 拖拽栏标题跟着配置走，用来目视确认 titleOf 生效
  titleOf: (config) => (config.note ? `测试台 : ${config.note}` : '测试台'),
});
