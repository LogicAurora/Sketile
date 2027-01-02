<!-- 最后验证: 2027-01-02（tsc 通过；编辑器交互未实测） -->

# 05 块生命周期

## 三种状态

- **Active（live）**：真实 Vue 组件链挂载（PluginBlockHost → 块组件 → BlockShell → SkCanvasComponentBase → ResizeBox），编辑器完整运行
- **Ghost（snapshot）**：超出动态 live 距离或预算，Vue 组件整体卸载，只渲染纯元素占位 `div.drag-wrapper.block-ghost`，内容为可复用的 DOM 快照节点
- **Ghost（empty）**：超出快照保留带/预算，同一占位元素但不挂内容，回到 live 距离时按 config 重建
- **Removed**：已删除

## 图 5.1 块虚拟化状态机

```mermaid
stateDiagram-v2
  [*] --> Active: addComponent / load
  Active --> GhostSnapshot: 超出动态 live 距离或 live 预算<br/>virtualizeBlock() 克隆 DOM 节点
  Active --> GhostEmpty: 同时超出快照保留带/预算<br/>不克隆直接留空
  GhostSnapshot --> Active: 进入 live 距离 / 被固定 / 聚焦<br/>重建组件 + applyBlockScrolls
  GhostEmpty --> Active: 进入 live 距离 / 被固定 / 聚焦
  GhostSnapshot --> GhostEmpty: 超出快照保留带或快照预算<br/>clear-snapshot
  Active --> Removed: deleteSelected
  GhostSnapshot --> Removed: deleteSelected
  GhostEmpty --> Removed: deleteSelected
  Removed --> [*]
```

## 图 5.2 isBlockPinned 判定

```mermaid
flowchart TD
  A["isBlockPinned(item)"] --> B{"state.selectedIds.has?"}
  B -->|是| Z["true 不虚拟化"]
  B -->|否| C{"customDrag.draggingUuids.has?"}
  C -->|是| Z
  C -->|否| D{"resizeSession.uuid === item.uuid?"}
  D -->|是| Z
  D -->|否| E{"popupBlockUuid / popupActiveUuid === item.uuid?"}
  E -->|是| Z
  E -->|否| F{"richTextDropTargetId === item.uuid?"}
  F -->|是| Z
  F -->|否| G{"distanceOf(item) <= mountDistance<br/>（已挂载块按 releaseDistance 释放）或 focusedUuid 命中?"}
  G -->|是| Z
  G -->|否| H["false 走 ghost 占位"]
```

> 以下情况永不虚拟化：选中 / 拖拽中 / resize 中 / popup 打开 / 富文本落点目标。
> 富文本沉浸模式只改变块的呈现位置：根节点 Teleport 到 `body` 并以 `fixed` 铺满视口，块本身仍保持选中、不参与虚拟化；退出时重新按块尺寸还原。根换成 Teleport 后父级的 `resizestart / resizing / resizestop / dragstart` 监听不会自动落到块壳，`RichTextEditor` 用 `useAttrs()` 合并进 `shellProps` 显式转发。

## 图 5.3 虚拟化任务扫描与空闲分片

```mermaid
flowchart TD
  A["reconcileVirtualBlocks"] --> B["computeVirtualMetrics<br/>按视口算 mount/release/snapshot 距离<br/>再按 visibleCount 算 live/snapshot 预算"]
  B --> C["seedVirtualPlaceholders<br/>首次渲染前标记超出 live 距离的块为空占位"]
  C --> D["startVirtualPass<br/>按到视口距离排序 items + cursor"]
  D --> E["requestIdleCallback<br/>超时 80ms；不支持时回退 rAF"]
  E --> F["runVirtualReconcileSlice<br/>空闲预算内最多扫描 512 项"]
  F --> G{"画布正在平移？"}
  G -->|是| Z["中止本轮，平移落定后按最新视口重扫"]
  G -->|否| H{"需要 mount / release / clear？"}
  H -->|否| I{"扫描完成？"}
  I -->|否| E
  I -->|是| J{"期间收到新调度？"}
  J -->|是| D
  J -->|否| Z["结束"]
  H -->|是| K["按当前 live/snapshot 距离与固定状态复核"]
  K --> L["更新 virtualSnapshots（DOM 节点或空串）"]
  L --> M["restoreScrollsSoon"]
  M --> E
```

> 预热距离动态计算：`mountRadius = clamp(min(vw, vh) * 0.35, 160, 480)`，`releaseRadius = mountRadius * 1.6` 做迟滞（挂载用 `mountRadius`、已挂载块退到 `releaseRadius` 之外才释放），`snapshotRadius = releaseRadius * 2`；同时叠加数量预算：`liveBudget = max(24, visibleCount + 12)`、`snapshotBudget = max(64, visibleCount * 2)`，按距离取第 K 个作为实际阈值。密集网格、缩放到 0.5、窗口变大都不会让活实例数失控。
> 新增远端块在首次渲染前只做纯元素空占位；实例换手在 idle slice 的空闲时间预算内批量执行，优先处理最近视口的块；平移期间暂停挂载与销毁，继续平移会中止旧视口扫描，停下后按最新视口重新计算。
> Vue 组件与 DOM 仍必须在主线程实例化；这里通过主动让出主线程降低单次阻塞，不是 Worker 后台挂载。
> 插件配置/快照回调失败时记录块 UUID 并保留当前实例，扫描继续处理后续块，避免 idle pass 卡在活动状态。

## 图 5.4 virtualizeBlock 内部

```mermaid
flowchart TD
  A["virtualizeBlock(item)"] --> B["查 .drag-wrapper[data-uuid] .inner-component"]
  B --> C{"存在？"}
  C -->|否| Z["返回空串"]
  C -->|是| D["flushConfig() ?? saveConfig() 落回 config"]
  D --> E["scrollRecordsOf 记录滚动位置"]
  E --> F["snapshotHtml() 自定义 HTML<br/>或 root.cloneNode(true)"]
  F --> G["sanitizeSnapshotRoot 遍历删 contenteditable/tabindex<br/>与 CodeMirror/选区/浮层等辅助节点"]
  G --> H["virtualSnapshots[id] = DOM 节点<br/>（自定义 HTML 才解析一次）"]
```

- SDK 宿主块的 `snapshotHtml()` 按注册项的 `snapshot` 声明产出：`'html'` 取块内 DOM、`'none'` 留占位、
  函数则自绘（canvas / WebGL / iframe 类必须自绘，DOM 克隆是空白）。
- 无论哪条路线，快照都仍过一遍 `sanitizeSnapshotRoot`，并保留 `.inner-component` 类的交接约束。
- 快照存 DOM 节点而不是 HTML 字符串：ghost 以 `v-block-snapshot` 指令直接 append 节点，不再重新解析；退到快照保留带外直接写空串占位，跳过 DOM 克隆。
- 代码块未聚焦时渲染静态高亮 `<pre>` 与顶部工具栏，`virtualizeBlock` 克隆到的是轻量静态视图而不是 CodeMirror DOM。

> 顺序很重要：**先 saveConfig → 再记录滚动 → 最后克隆 DOM**。实例一去，doc 与 DOM 都取不到。
> ghost 占位没有活组件实例，`syncComponentData` 统一跳过所有虚拟化块，避免默认状态覆盖已落库的 config；`componentRefs` 只保证 live 块存在。富文本未挂载时还会让 `saveConfig` 返回 `undefined`。

## 图 5.5 自动高度与光标跟随（组件内实现）

```mermaid
flowchart TD
  A["useDocChange / RO 回调"] --> B["RichTextEditor.syncAutoHeight()"]
  B --> C["测 .editor-scroll.offsetHeight + 10"]
  C --> D["componentController.resizeTo({ height })"]
  D --> E["SkCanvas resizeBlockTo → applyBlockSize"]
  E --> F["propagateLinkedEdges 联结群<br/>heightChangable=false 的块不改高"]
  F --> G["pushOverlapped<br/>按起始方位：右侧推右 / 下方推下"]
  G --> G2["pruneDetachedLinks<br/>剔除已不贴合的链接"]
  G2 --> H["scheduleGeometryRefresh + markLayoutDirty"]
  C --> I["canvasController.getViewData()"]
  I --> J["光标超出视口底部 → panBy(0, -over)"]
```

> `heightChangable` 由块组件注册项声明（富文本 autoHeight 时不可改高），画布与 base 共用同一判定；`isPanning` 由 `getViewData` 提供，拖拽平移期间组件不跟随光标；光标跟随只在 `document.activeElement` 落在本块编辑器内时执行，虚拟化重新挂载或后台测高触发的自动高度同步不得平移画布。
> 内嵌组件节点视图同步解析注册表、首帧即最终高度，doc change 后同步测高并 nextTick 补测，避免段落拖拽重建节点视图时量到旧 DOM。
> 拖宽度手柄期间内容的 `resizeTo({ height })` 会被画布每帧重算覆盖，所以 `applyResizeLayout` 对不可改高的块改用当前 `layout.h`（内容刚回填的值），会话结束后块高才不会被拉回起始高度。
> 组件自己调用 `resizeTo` 不受 changable 拦截；自动大小（如图片块）在尺寸落定后把两轴都置为不可变，手柄随之收掉。
>
> `pushOverlapped` 按**变更前**的起始矩形判断方位：原本贴在右侧的块横向右推（横向联结群跟随），原本在下方/底边贴合的块纵向推下；变宽后新产生的横向重叠不会再被误判成「下方块」，也不会把侧边块推到下面。
> 尺寸传播落定后 `pruneDetachedLinks` 会按 `isAdjacent` 复查所有链接；受 min/max 钳制或推挤而不再贴合的链接会被剔除，避免出现「看不到链接线但拖拽仍联动」。

## 图 5.6 Mermaid 块预览、平移与导出

```mermaid
flowchart TD
  A["编辑 Mermaid 源码"] --> B["异步渲染 SVG"]
  B --> C{"渲染成功？"}
  C -->|否| D["块内显示语法错误"]
  C -->|是| E["预览区按视口适配 SVG"]
  E --> F["缩放按钮调整比例"]
  E --> G["指针拖动平移"]
  E --> H["导出按钮"]
  H --> I["克隆 SVG 并读取 viewBox"]
  I --> J["Canvas 栅格化为 PNG"]
  J --> K["下载完整图表"]
```

- 缩放与平移只改变块内预览，不修改 Mermaid 源码；导出使用完整 SVG，不受预览缩放和平移影响。
- 虚拟化快照保留渲染后的 SVG；渲染失败时回退为转义后的源码。

## 维护提示

- 新增"固定块"条件 → 更新图 5.2
- 改虚拟化顺序 → 更新图 5.4
- 改虚拟化边距或分批策略 → 更新图 5.1 / 5.3
- 改 autoHeight 推挤 → 更新图 5.5，并补充相关回归验证
- 自动高度的测量、`resizeTo` 与光标跟随都在 `RichTextEditor.vue` 内，画布只保留通用 `applyBlockSize`
