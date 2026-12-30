<p align="center">
  <img src="./crates/rnote-ui/data/icons/scalable/apps/rnote.svg" alt="Rnote 图标" width="96">
</p>

<h1 align="center">Rnote Plus</h1>

<p align="center"><strong>在 Windows 上记手写笔记、批注 PDF、绘制无限画布</strong></p>

<p align="center">
  <a href="https://github.com/Dysnyma/rnote-plus/releases">全部版本</a> ·
  <a href="https://github.com/Dysnyma/rnote-plus/blob/dev/docs/build-win.md">构建指南</a> ·
  <a href="https://github.com/Dysnyma/rnote-plus/blob/extreme-preview/docs/extreme/README.md">性能实验</a> ·
  <a href="https://github.com/Dysnyma/rnote-plus/issues">反馈问题</a>
</p>

Rnote Plus 是由 [Dysnyma](https://github.com/Dysnyma) 维护的 [Rnote](https://github.com/flxzt/rnote) 非官方衍生项目。我们保留原有的压感书写、矢量绘图和文档批注功能，重点改进 Windows 分屏、全屏切换和大文档编辑体验。

## 下载 Windows x64 版

**第一次使用，推荐常规版安装包。** 如果想免安装运行，可以下载便携包。两个版本均基于 0.15.0，使用各自的程序名和配置目录。

| 版本 | 适合场景 | 安装版 EXE | 便携版 ZIP |
| --- | --- | --- | --- |
| [**常规版 0.15.0**](https://github.com/Dysnyma/rnote-plus/releases/tag/plus-v0.15.0) | 课堂笔记、日常书写、课件批注 | [下载安装包](https://github.com/Dysnyma/rnote-plus/releases/download/plus-v0.15.0/Rnote-Plus-0.15.0-Windows-x64-Setup.exe) | [下载便携包](https://github.com/Dysnyma/rnote-plus/releases/download/plus-v0.15.0/Rnote-Plus-0.15.0-Windows-x64-Portable.zip) |
| [**极端预览版 · 第四阶段**](https://github.com/Dysnyma/rnote-plus/releases/tag/plus-v0.15.0-extreme.4) | 用文档副本测试大画布和密集笔迹 | [下载安装包](https://github.com/Dysnyma/rnote-plus/releases/download/plus-v0.15.0-extreme.4/Rnote-Plus-Extreme-0.15.0-Phase4-Windows-x64-Setup.exe) | [下载便携包](https://github.com/Dysnyma/rnote-plus/releases/download/plus-v0.15.0-extreme.4/Rnote-Plus-Extreme-0.15.0-Phase4-Windows-x64-Portable.zip) |

每个版本的发布页都附有 `SHA256SUMS.txt`，可用于核对下载文件。GitHub 自动生成的 **Source code** 是源码，直接使用请下载上表中的 EXE 或 ZIP。

### 安装与更新

- **安装版**　运行安装程序，保留独立安装目录。原版 Rnote、常规版和极端预览版请分别安装。
- **便携版**　将 ZIP 完整解压到可写目录，双击 `Rnote Plus Portable.exe` 或 `Rnote Plus Extreme Preview Portable.exe`。首次启动会在旁边创建 `data` 文件夹。
- **更新便携版**　先关闭程序，将新版解压到新目录。保留旧版 `data` 中的设置、缓存和恢复草稿，另行备份保存在其他位置的笔记。

> [!IMPORTANT]
> 两个版本都使用 `.rnote` 文件。跨版本编辑重要笔记前，请先复制文档，另存后重新打开，核对 PDF 页面、笔迹和图片位置。请勿让多个程序同时写入同一文件。预览版遇到无法完整保留的未知字段时会拒绝打开，请使用创建该文档的版本处理原件。

## 用它做什么

- **记笔记**　使用压感笔、荧光笔、橡皮擦和文字工具，按习惯设置笔侧键。
- **批注课件**　导入 PDF、位图或 SVG，在页面上手写标记，导出 PDF 或图片。
- **整理思路**　选择固定页面、纵向连续页面或无限画布，框选内容后移动、旋转和缩放。
- **管理文档**　在工作区浏览文件，通过多个标签页切换笔记，支持自动保存。

![Rnote 的手写、绘图与画布界面示例](./crates/rnote-ui/data/screenshots/overview.png)

<details>
<summary>查看更多界面示例（沿用上游 Rnote 截图，Windows 标题栏可能不同）</summary>

![选区编辑](./crates/rnote-ui/data/screenshots/selection.png)
![输入文字](./crates/rnote-ui/data/screenshots/typewriter.png)
![专注模式](./crates/rnote-ui/data/screenshots/focus-mode.png)
![工作区](./crates/rnote-ui/data/screenshots/workspaces.png)
![文档设置](./crates/rnote-ui/data/screenshots/document-settings.png)
![笔侧键设置](./crates/rnote-ui/data/screenshots/action-shortcuts.png)

</details>

## 两个版本有什么区别

### 常规版

使用 Windows 原生窗口边框，改进分屏、最大化和高 DPI 下的显示。修复反复按 **F11** 切换全屏时窗口逐渐缩小和键盘焦点丢失的问题，支持 **Ctrl+Y** 重做。保存时兼顾 Rnote 0.14.2 的笔迹坐标顺序。

[窗口与分屏测试](https://github.com/Dysnyma/rnote-plus/blob/dev/docs/windows-window.md) · [全屏与双屏回归记录](https://github.com/Dysnyma/rnote-plus/blob/dev/docs/windows-fullscreen.md)

### 极端预览版

在常规版的基础上优化大文档加载、视口渲染和首次编辑。第四阶段使用 10 万条笔迹做了五轮 GTK 回放，模拟书写的绘制间隔 P95 从 15.99 ms 降至 8.99 ms。回放在隐藏桌面运行，真实数位笔到屏幕的延迟仍需实机测量。超大文档的撤销历史仍可能占用较多内存。

| 快捷键 | 功能 |
| --- | --- |
| **Ctrl+Shift+M** | 打开或关闭性能监视器，默认关闭 |
| **Ctrl+Alt+M** | 导出当前标签页的采样数据为 CSV，请在关闭面板或切换标签页前使用 |

[第四阶段实测报告](https://github.com/Dysnyma/rnote-plus/blob/plus-v0.15.0-extreme.4/docs/extreme/phase4-report.md) · [监视器说明](https://github.com/Dysnyma/rnote-plus/blob/plus-v0.15.0-extreme.4/docs/extreme/performance-monitor.md) · [文档安全说明](https://github.com/Dysnyma/rnote-plus/blob/plus-v0.15.0-extreme.4/docs/extreme/document-safety.md)

## 源码与反馈

本项目使用 Rust、GTK4 和 Libadwaita，Windows 构建采用 MSYS2 UCRT64、Meson 和 Inno Setup 6。

| 分支 | 内容 |
| --- | --- |
| [`main`](https://github.com/Dysnyma/rnote-plus/tree/main) | 仓库首页和上游代码基线 |
| [`dev`](https://github.com/Dysnyma/rnote-plus/tree/dev) | 常规版开发与 [Windows 构建步骤](https://github.com/Dysnyma/rnote-plus/blob/dev/docs/build-win.md) |
| [`extreme-preview`](https://github.com/Dysnyma/rnote-plus/tree/extreme-preview) | 极端预览版开发与 [性能实验记录](https://github.com/Dysnyma/rnote-plus/blob/extreme-preview/docs/extreme/README.md) |

如需构建与下载包对应的版本，请使用发布页的标签。报告问题时，请在 [Issues](https://github.com/Dysnyma/rnote-plus/issues) 写明版本、安装方式、Windows 版本和复现步骤。窗口问题请附显示器缩放比例，手写问题请附笔和设备型号。涉及私人笔记时，请尽量提供可复现问题的脱敏样本。

## 许可证与致谢

本项目沿用 [GPL-3.0-or-later](./LICENSE) 许可证。感谢 Felix Zwettler、[Rnote 贡献者](./AUTHORS)和翻译者。图标与界面示例来自上游 Rnote。随附资源的授权信息见[字体许可](./crates/rnote-engine/data/fonts/LICENSES.md)和[笔声音效许可](./crates/rnote-engine/data/sounds/LICENSES.md)。

感谢 [Freesound](https://freesound.org/) 的音效贡献者、[Rough.js](https://roughjs.com/) 的手绘图形算法及 [Pizarra](https://pizarra.categulario.xyz/en/) 带来的设计启发。其他平台的原版安装说明和社区资源请参阅 [Rnote 上游仓库](https://github.com/flxzt/rnote)。

Copyright (C) 2023 The Rnote Authors
