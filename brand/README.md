# Sketile 品牌图标套件

![Sketile 品牌图标套件总览](./overview.png)

三层瓦片沿对角线叠放，组成块状 **S**；左上与右下的切边落在同一条 45° 直线上，连接处用 14 单位圆角过渡。

## 色彩

| 名称   | 色值      | 用途                         |
| ------ | --------- | ---------------------------- |
| 品牌紫 | `#5B4BC4` | 主瓦片、单色版本、主题色     |
| 叠层紫 | `#8E82E5` | 后两层瓦片、文件折角         |
| 墨色   | `#1E1750` | 浅色底上的字标               |
| 深底   | `#1B1450` | 反白版本展示背景（非标志色） |
| 白     | `#FFFFFF` | S 字形、反白版本             |

## 文件结构

| 路径                                                    | 内容                                                                                                                                                |
| ------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| `symbol/sketile-mark-color.svg`                         | 彩色主标记（与 `src-tauri/icons/source/app-icon.svg` 相同）                                                                                         |
| `symbol/sketile-mark-{mono,black,white}.svg`            | 单色 / 黑色 / 白色，S 为真实镂空，可任意换色                                                                                                        |
| `symbol/sketile-mark-small.svg`                         | 小尺寸切图：单层瓦片轮廓 + 白色 S，用于 16–24 px                                                                                                    |
| `lockup/sketile-lockup-{horizontal,stacked}*.svg`       | 横排 / 竖排组合，含彩色、单色、黑色、白色                                                                                                           |
| `file/sketile-file-{color,mono,black,white}.svg`        | `.mdrf` 文件图标主稿                                                                                                                                |
| `web/`                                                  | `favicon.ico`、`favicon.svg`、16/32/48 PNG、`apple-touch-icon.png`、`icon-192/512.png`、`maskable-512.png`、`site.webmanifest`、`head-snippet.html` |
| `presentation/brand-board.html`、`presentation/slides/` | 5 页品牌展示板（readme、app-icon、website、terminal、sticker、social 场景）                                                                         |
| `overview.html`、`overview.png`                         | 本总览图的 HTML 源与成图                                                                                                                            |

各平台可直接使用的应用图标在 `src-tauri/icons/`，`.mdrf` 系统级图标（32–512 PNG、`mdrf.ico`、`mdrf.icns`、scalable SVG）在 `src-tauri/icons/mimetypes/`。

## 使用规则

- **浅色底**：彩色主标记或横排彩色组合；单色版本用 `#5B4BC4` 或黑色。
- **深色底**：白色单色标记（镂空处透出底色）或横排反白组合。
- **最小尺寸**：完整彩色标记不小于 24 px；再小改用 `sketile-mark-small.svg`。
- **留白**：四周至少留出标记高度的 1/4。
- **不要**：拉伸变形、旋转、给叠层加渐变或阴影、给标记描边、改动 45° 切边与圆角比例、在深色底上用墨色字标。
- **字标**：`Sketile` 由 Roboto Black 转曲（Apache License 2.0），间距已随组合固定，不要重新设置字体。
- **Web 图标**：把 `web/` 下的文件复制到站点根目录，并引用 `web/head-snippet.html` 中的标签。
