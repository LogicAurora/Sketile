<!-- 最后验证: 2027-01-02（tsc、Vite 构建通过；编辑器交互未实测） -->

# 02 跨组件契约

> 这个系统真正的接口不是函数签名，而是**事件名和 DOM 选择器**。改任何名字前先查这两张表。

## 图 2.1 CustomEvent 契约

```mermaid
flowchart LR
  subgraph 派发方
    MC["SkCanvas"]
    RTE["RichTextEditor"]
    BH["block-handle"]
    UBD["useBlockDrag"]
    VCN["vue-component"]
  end

  MC -->|"Sketile:canvas-transform"| RTE
  MC -->|"Sketile:canvas-transform"| BH
  MC -->|"Sketile:canvas-transform"| UHS["useHoverState"]
  MC -->|"Sketile:canvas-transform"| UHU["useHoverUi"]
  MC -->|"Sketile:block-selection"| UHU

  BH -->|"Sketile:block-popup"| MC
  BH -->|"Sketile:block-popup-top"| MC
  BH -->|"Sketile:block-handle-active"| MC

  RTE -->|"Sketile:scrollbar-drag"| BH
  RTE -->|"Sketile:rich-text-read-only"| VCN
  RTE -->|"Sketile:rich-editor-immersive"| MC
  RTE -->|"Sketile:rich-editor-immersive"| ED["Editor"]

  UBD -->|"Sketile:canvas-pan"| MC
  VCN -->|"Sketile:extract-component"| MC
```

### 事件明细

| 事件名                          | 派发方            | 监听方                                                     | 目的                                                                                         |
| ------------------------------- | ----------------- | ---------------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| `Sketile:canvas-transform`      | SkCanvas          | RichTextEditor / block-handle / useHoverState / useHoverUi | pan/zoom 变化                                                                                |
| `Sketile:block-selection`       | SkCanvas          | useHoverUi                                                 | 块选中变化                                                                                   |
| `Sketile:block-popup`           | block-handle      | SkCanvas                                                   | popup 遮挡 tm 手柄                                                                           |
| `Sketile:block-popup-top`       | block-handle      | SkCanvas                                                   | popup 上方开启                                                                               |
| `Sketile:block-handle-active`   | block-handle      | SkCanvas                                                   | popup 激活                                                                                   |
| `Sketile:canvas-pan`            | useBlockDrag      | SkCanvas                                                   | 拖拽贴边驱动画布平移（经 `panCanvasBy` → `animatePanTo` 缓出补帧）                           |
| `Sketile:open-editor-note`      | SidebarFilesPanel | Editor                                                     | 侧边栏点击文件交给已挂载编辑器切标签（保留未保存快照）                                       |
| `Sketile:extract-component`     | vue-component     | SkCanvas                                                   | 插入组件拖出成块                                                                             |
| `Sketile:rich-text-read-only`   | RichTextEditor    | vue-component                                              | 只读态同步                                                                                   |
| `Sketile:scrollbar-drag`        | RichTextEditor    | block-handle                                               | 滚动条拖拽时收 popup                                                                         |
| `Sketile:rich-editor-immersive` | RichTextEditor    | SkCanvas / Editor                                          | 沉浸模式开关：块 Teleport 到 body 铺满视口，Editor 关闭画布菜单，SkCanvas 把选区浮层抬到顶层 |

## 图 2.3 块 SDK 契约（`src/Controls/Canvas/Sdk/`）

```mermaid
flowchart LR
  P["块内容 / 设置组件"] -->|"ctx.setConfig(patch)"| H["PluginBlockHost"]
  H -->|"handlers.writeConfig"| MC["SkCanvas"]
  MC -->|"snapshotHtml()"| H
  MC -->|"flushConfig()"| H
  H -->|"applyConfig(config)"| H
```

| 宿主调用                                 | 块侧实现                                                | 用途                          |
| ---------------------------------------- | ------------------------------------------------------- | ----------------------------- |
| `snapshotHtml()`                         | 按 `snapshot` 声明返回静态 HTML（函数形式可读块内 DOM） | 虚拟化                        |
| `flushConfig()`                          | 返回内存中的 config                                     | 保存与虚拟化前落库            |
| `applyConfig(config)`                    | 覆盖内存 config                                         | 载入文档                      |
| `resolveDropAtElement` / `scrollContent` | 由块组件调 `ctx.setDropHandlers` 注册                   | 接收画布拖入                  |
| `ctx.getView()`                          | 读画布视图                                              | 插件不接触 DOM 坐标与原始事件 |
| `ctx.focus()`                            | 块内编辑接管输入时调，画布选中并置顶该块、聚焦其内容    | 选中态不被前一个块占住        |
| `handlers.selectBlock()`                 | 编辑器获得焦点时只同步画布选中态与层级，不重设内部焦点  | 光标与嵌入控件焦点保持不变    |
| `blockUuid` prop                         | 嵌入节点自带 uuid，附件类块用它开组件目录               | 富文本内读写组件数据          |
| `onUpdateProps(patch)`                   | 一次合并多个 props                                      | 表格 / 任务等结构化块         |
| `EMBED_SETTINGS_HOST_KEY`                | 插入块设置面板的 Teleport 宿主（`Ref<HTMLElement>`）    | 块作者提供自己的设置 UI       |

- 插入命令 `insertVueComponent(At)(pos, name, props, uuid?)`：从画布块拖入时传源块 uuid，数据目录可直接复用；
  `vueComponent` 是行内原子节点，插入后光标留在节点后，**不建立 NodeSelection**；组件用块级包裹另起一行、内部浮动排版，块前文字留在原行，块后正文在旁边及下方环绕。
- 富文本块的最小宽度随当前插入组件的最大 `minWidth` 调整，并预留右侧滚动轨道与环绕间距；插入后不够宽时扩展富文本块，禁止压缩插入组件。
- 粘贴/复制走节点 spec 的 `toDOM` / `parseDOM`：`data-uuid` 需过 `isValidComponentUuid`，`data-props` 解析失败退回空对象，
  宽度高度非法值退回默认值。编辑器内 Ctrl+C/V 由 `embedPasteRule` 在 `transformPasted` 阶段换新 uuid 并复制数据目录（拖拽搬家除外）；
  画布复制块时由 `remapEmbedUuids` 做同样处理。输入 `+` 触发 `PlusMenu`（同 `/`、`@` 的 Autocomplete 输入菜单），候选来自注册表声明了 `embed` 的块，选中后经 `insertVueComponent` 插入。外部富文本 / markdown 粘贴由 `clipboardPastePlugin` 的 `handlePaste` 接管：
  HTML 经 DOMPurify 清洗，`pre` / `table` / `img` 转成对应内嵌块节点（`pre` 的 mermaid 语言生成 `MermaidBlock`），纯文本识别出 markdown 或 mermaid 源码时才转富文本 / 图表块；
  内部复制仍靠 `data-pm-slice` 让行默认解析路径。
- 拖出成块（`Sketile:extract-component`）在 pointerdown 触发：画布新建块并让指针压在拖拽栏上，随后按普通画布块拖拽接管（`startCustomDrag`），后续移动、吸附与落回富文本都复用既有拖拽逻辑；异步块组件首帧晚于拖拽开始时，由拖拽帧内 `ensureDragDom` 补缓存 DOM。`detail.uuid` 沿用源节点 uuid，组件数据目录无需搬迁，仅当 uuid 已被占用（节点被复制过）时才新起 uuid 并 `copyComponentFiles` 复制目录。

- 块组件根是 `BlockShell`（`SkCanvasComponentBase` 的自动属性版），设置面板写 `#settings` 插槽；`useBlockContext()` 取 ctx。
- 虚拟化由壳统一：`virtualized` / `snapshot` 经 `BlockShell` 传给 `SkCanvasComponentBase`，块内不再写 `v-if`。
- `titleOf` / `iconOf` 让拖拽栏标题随 config 变化，缺省用注册项的 `title` / `icon`。
- `statusHintOf` 提供单选该块时的状态条提示，缺省走通用提示。
- 富文本内嵌组件按 `embed.nodeName` 反查同一注册表（`embeddedBlockOf`），不再有第二份组件映射。
- 块定义经 `import.meta.glob('../Components/**/*.block.ts')` 自动注册，组件按同名 `.vue` 异步加载。
- `devOnly: true` 的块（测试台）照常注册与渲染，但不进添加轮盘，只有开启开发者模式后才出现；该开关存在设置里，与构建环境无关。

## 图 2.2 DOM 选择器契约

```mermaid
flowchart TB
  subgraph 定义方
    MC["SkCanvas 定义<br/>.canvas-container<br/>.canvas<br/>.handle-tm<br/>.selected-outline<br/>.selected-outline-union<br/>.outline-band-outer<br/>.outline-band-inner"]
    MCB["SkCanvasComponentBase 定义<br/>.floating-handle<br/>.side-settings<br/>.block-container"]
    RB["ResizeBox 定义<br/>.drag-wrapper[data-uuid]"]
    RTE["RichTextEditor 定义<br/>.editor-wrapper<br/>.editor-scroll<br/>.editor-scroll-shell<br/>.custom-scrollbar"]
    PK["ProseKit 定义<br/>.ProseMirror"]
    BH["block-handle 定义<br/>.block-handle-popup[data-uuid]<br/>.block-handle-positioner[data-owner]"]
  end

  subgraph 读取方
    UBD["useBlockDrag"]
    UHS["useHoverState"]
    UHU["useHoverUi"]
    BHU["blockHandleUtils"]
    BH2["block-handle"]
    MC2["SkCanvas"]
  end

  MC --> UBD
  MC --> BHU
  RB --> UBD
  RB --> UHS
  RB --> UHU
  RB --> BHU
  RTE --> UBD
  RTE --> UHU
  RTE --> BHU
  PK --> UBD
  PK --> UHS
  PK --> UHU
  BH --> BHU
  BH --> BH2
  BH --> MC2
```

> `Sketile:canvas-transform` 与 `Sketile:block-selection` 都在每次 pan/zoom 帧重派，
> 富文本侧的监听统一走 `editorGlobalEvents.ts` 的共享派发（同类事件全局只挂一份，按事件目标反查归属块，只有归属块或处于交互态的块会执行），
> 不要再往组件里加 `window.addEventListener`，否则开销随块数线性增长。

### 选择器明细

| 选择器                                                                    | 定义处                                                  | 读取方                                                                          |
| ------------------------------------------------------------------------- | ------------------------------------------------------- | ------------------------------------------------------------------------------- |
| `.canvas-container`                                                       | SkCanvas                                                | useBlockDrag / blockHandleUtils / useHoverState                                 |
| `.canvas`                                                                 | SkCanvas                                                | block-handle（Teleport 目标） / blockHandleUtils                                |
| `.drag-wrapper[data-uuid]`                                                | ResizeBox                                               | 几乎全部                                                                        |
| `.component-settings-menu`                                                | SkCanvasComponentBase                                   | 块设置菜单（挂 body、视觉坐标）                                                 |
| `.editor-wrapper`                                                         | RichTextEditor                                          | useBlockDrag / useHoverUi                                                       |
| `.editor-scroll`                                                          | RichTextEditor                                          | blockHandleUtils / useHoverUi                                                   |
| `.ProseMirror`                                                            | ProseKit                                                | 所有 hook                                                                       |
| `.block-handle-popup[data-uuid]`                                          | block-handle                                            | block-handle / useBlockDrag                                                     |
| `.block-handle-positioner[data-owner]`                                    | block-handle                                            | blockHandleUtils                                                                |
| `.handle-tm` / `.floating-handle` / `.side-settings`                      | SkCanvas（`.handle-tm`）/ SkCanvasComponentBase（浮层） | useHoverState / useHoverUi                                                      |
| `.selected-outline[data-uuid]`                                            | SkCanvas                                                | SkCanvas（单选描边环、拖拽期命令式跟随）                                        |
| `.selected-outline-union` / `.outline-band-outer` / `.outline-band-inner` | SkCanvas                                                | SkCanvas（多选并集轮廓、拖拽期命令式跟随；整层画不出归属块，故 z 恒低于拖拽栏） |
| `.custom-scrollbar` / `.editor-scroll-shell`                              | RichTextEditor                                          | block-handle                                                                    |

## 维护提示

- **改任何事件名或选择器名 → 先查这两张表**，再 grep 确认
- 新增事件 / 选择器 → 同步更新图与表
- 块内组件经 `COMPONENT_CONTROLLER_KEY` / `CANVAS_CONTROLLER_KEY` 申请移动、改尺寸、平移、缩放或读视图数据，不再直接触碰画布状态；自动高度经 `resizeTo`，光标跟随经 `getViewData` + `panBy`
