# Rnote Plus 极端预览版

`extreme-preview` 从 Rnote Plus 的 `dev` 提交 `1f22bb0a2ff8d58084ee3387eee7b9b09d019afe` 分出。该提交包含 `0eff42da`、`abba9981` 的 Windows 全屏修复和 `01c1aa9a` 的旧版文档位置修复。以 [Windows 全屏回归记录](../windows-fullscreen.md) 为起点验证此次实验。

2026-12-12 检查时，`origin/dev` 指向同一提交。在创建分支前检查了本地分支、`origin` 和 `upstream` 的分支引用及工作区。两个已有的未跟踪目录 `.workbuddy/` 与 `Workbuddy/` 保留在工作区。

| 项目 | 值 |
| --- | --- |
| 软件名称 | Rnote Plus Extreme Preview |
| 中文名称 | Rnote Plus 极端预览版 |
| GUI | `rnote-plus-extreme.exe` |
| CLI | `rnote-plus-extreme-cli.exe` |
| Release Application ID | `io.github.dysnyma.rnoteplus.extreme` |
| 配置目录 | `rnote-plus-extreme` |
| Windows 安装目录 | `Rnote Plus Extreme Preview` |

- [架构与热点](architecture.md)
- [开发路线](roadmap.md)
- [性能基准](benchmarks.md)
- [实验记录](experiments.md)
- [已知问题与待验收范围](known-issues.md)
- [构建、兼容性与共存](compatibility.md)

## 第二阶段

- [Performance Lab 对照实测与加载阶段分解](performance-lab.md)
- [从输入到 GSK 提交的渲染分析](rendering-analysis.md)
- [实时性能场景与采集方案](realtime-benchmark.md)

## 第三阶段

- [视口优化与交互基准](viewport-optimization.md)
- [缓存回收与失效](render-cache.md)
- [异步调度与正确性](render-scheduler.md)
- [文档安全与格式演进规范](document-safety.md)

## 第四阶段

- [阶段报告与交付](phase4-report.md) · [复现步骤](phase4-reproduction.md) · [原始数据](lab/results/2026-12-26)
- [首次编辑](first-edit-latency.md) · [GTK 实时回放](realtime-performance.md) · [输入延迟](input-latency.md)
- [内置监视器与数位笔验收](performance-monitor.md) · [内存和显存](memory-analysis.md)
- [百万笔迹](million-strokes.md) · [PDF 性能](pdf-performance.md) · [Windows 窗口](windows-investigation.md)
