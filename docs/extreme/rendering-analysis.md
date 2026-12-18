# 实时渲染分析

源码以 `551813b9` 为准。这里区分应用的 CPU 绘制、GTK 快照以及图形后端提交。实验室的 `warm_viewport_scan` 直接调用应用的调度路径，覆盖 CPU 遍历和缓存决策。帧呈现及纹理上传仍需专门采样。见 [实测报告](performance-lab.md) 和 [实时压测方案](realtime-benchmark.md)。

## 从输入到画面

1. `RnCanvas` 用 `EventControllerLegacy` 接收 GDK 事件。`handle_pointer_controller_event` 根据设备工具判定笔输入，过滤笔会话中混入的普通鼠标移动。`retrieve_pointer_elements` 将当前点和策略允许的 Motion 历史点反变换到文档坐标，带入压力和相对事件时间。每个点进入 `Engine::handle_pen_event` 和 `PenHolder`，一次 GDK 事件的 widget flags 合并后交给窗口。[输入](../../crates/rnote-ui/src/canvas/input.rs) · [PenHolder](../../crates/rnote-engine/src/pens/penholder.rs)
2. Brush 首次落笔插入 `BrushStroke`，同步生成初始图像。路径构建器根据配置产生简单、曲线或模型化路径。在 `EmitContinue` 时路径追加段，`append_rendering_last_segments` 同步用 Cairo/Piet 生成末尾段的位图，随后在同一线程创建对应节点。抬笔更新命中盒与树索引、记录历史，并调度最终笔迹的图像。中间预览段与最终位图间存在可定位的重复工作。当前笔还可以在快照中绘制构建器预览，需用阶段和序列号验证同一批段是否同时出现。[画笔状态机](../../crates/rnote-engine/src/pens/brush.rs) · [Render Component](../../crates/rnote-engine/src/store/render_comp.rs)
3. 视口调度和整条笔迹的异步再生使用 Rayon，返回 `UpdateStrokeWithImages`。`RenderComponent` 保留 CPU `Image` 和 GSK 节点，以及 `Dirty`、`BusyRenderingInTask`、`Complete`、`ForViewport` 的状态。GUI 的 GLib 本地 future 接收结果，在主线程校验状态和图像比例，转换为 `GdkMemoryTexture`、`TextureNode` 和 `TransformNode`，然后发出重绘标志。收到大量已就绪任务时，这个消费循环每条都更新，源码未设每帧时间预算。具体是否造成主线程争用需要采样。[任务接收](../../crates/rnote-ui/src/canvas/mod.rs) · [引擎合并任务](../../crates/rnote-engine/src/engine/mod.rs) · [图像转换](../../crates/rnote-engine/src/image.rs)
4. `handle_widget_flags` 调用 `canvas.queue_draw()`。`RnCanvas::snapshot` 添加可见范围裁剪，`Engine::draw_to_gtk_snapshot` 添加相机变换、阴影、文档裁剪、背景和页边框。它查询与视口相交的树项，按层与时间排序，重挂可见笔迹的缓存节点，最后画临时笔工具覆盖层。荧光笔逐条嵌套 Multiply 混合节点，保持当前叠放语义。大量荧光笔可能增加合成开销。GTK 在 Paint 阶段组织 widget 的快照并缓存 widget 节点，GSK 将场景树转换成图形后端命令。 [应用快照](../../crates/rnote-engine/src/engine/rendering.rs) · [GTK 绘制模型](https://docs.gtk.org/gtk4/drawing-model.html)
5. Windows 启动时默认请求 `GSK_RENDERER=vulkan`，并为 GDK 启用 DirectComposition 路径。GTK 可因初始化、驱动或环境覆盖选择其他后端。当前 GPU 的主要职责是显示、变换和合成已由 Cairo 生成的图像。`GdkMemoryTexture` 使用现有 `glib::Bytes`，只看 Rust 侧的引用关系无法测定 GSK 的实际上传次数、驱动复制次数或同一纹理的 GPU 驻留。采样时记录实际 renderer，并核对上传与 present 事件。 [Windows 环境](../../crates/rnote-ui/src/env.rs) · [GSK renderer](https://docs.gtk.org/gsk4/method.Renderer.render.html)

按本机版本对应的 GTK 4.24.2 源码，`gsk_renderer_render` 对比上次与本次根节点，合并传入区域并在首帧等条件下扩大到整个 surface。GPU renderer 用 GDK draw context 的实际更新区域渲染后备缓冲。选择 Vulkan 时，GSK 将操作写入 cmd buffer 并调用 `vkQueueSubmit`，随后 GDK 用信号量同步调用 `vkQueuePresentKHR`。设备支持 incremental present 时还传入更新矩形。`queue_draw`、GTK 快照、Vulkan submit 和可见呈现是不同的计时点。 [GSK 节点 diff](https://raw.githubusercontent.com/GNOME/gtk/4.24.2/gsk/gskrenderer.c) · [GPU renderer](https://raw.githubusercontent.com/GNOME/gtk/4.24.2/gsk/gpu/gskgpurenderer.c) · [Vulkan 提交](https://raw.githubusercontent.com/GNOME/gtk/4.24.2/gsk/gpu/gskvulkanframe.c) · [GDK Vulkan 呈现](https://raw.githubusercontent.com/GNOME/gtk/4.24.2/gdk/gdkvulkancontext.c)

同版本 GSK 按 `GdkTexture` 对象及目标色彩状态查 GPU 缓存，未找到时进入上传路径。重挂原来的静态笔迹节点能保留纹理对象身份。背景即使保留原来的像素字节，重新构造 `MemoryTexture` 也会改变该对象身份，因此它是可单独追踪的上传候选。实际上传次数仍取决于绘制是否触及该节点、缓存有效性和运行的后端。 [纹理查找与上传](https://raw.githubusercontent.com/GNOME/gtk/4.24.2/gsk/gpu/gskgpunodeprocessor.c) · [GPU 缓存键](https://raw.githubusercontent.com/GNOME/gtk/4.24.2/gsk/gpu/gskgpucache.c)

## 已定位的调用与验证方向

| 现象 | 已知行为与成本 | 可验证的实验 |
| --- | --- | --- |
| 重绘与局部刷新 | `queue_draw` 使画布 widget 的缓存节点失效，下一次快照重组可见树。已有视口和文档裁剪、静态笔迹节点复用及后台栅格。底层损伤合并与实际写入像素量取决于 GTK/GSK 后端。GTK 4 公共 widget API 的基础失效单位是 widget。 | 分开统计 `queue_draw` 次数、实际快照次数、附加节点数及 GSK 损伤面积。先试图复用静态内容子树。内容块小且变化局部时评估 tile 或拆分静态、活动覆盖层。用重叠荧光笔、选择与裁剪比较像素。 [GTK 4 迁移说明](https://docs.gtk.org/gtk4/migrating-3to4.html) |
| 平移 | `CanvasLayout::allocate` 始终更新背景，视口越过预留区才触发内容再生。后台建图调度仍收集所有渲染键，逐个 `bounds()`，为屏外项清空缓存。已有 R-tree 只在绘制侧和其他查询中将候选缩小。背景函数每次从同一 tile `Image` 建一个 `MemoryTexture` 供该次快照中的全部 tiles 共用。 | 首先核对调度调用频率与已有活动缓存集合大小。之后比较直接复用 tile texture 和“R-tree 新候选 + 现有缓存/在途键”方案，保留当前预取、腾退和边缘状态规则。 [画布布局](../../crates/rnote-ui/src/canvas/canvaslayout.rs) · [背景更新](../../crates/rnote-engine/src/engine/rendering.rs) |
| 缩放 | 拖动中更新总变换并复用当前纹理。`image_scale()` 取永久缩放与显示比例。提交永久缩放时枚举非废弃对象、将缓存标脏、重建背景并调度视口图像。像素面积通常随实际图像比例呈二次增长。 | 分开测临时缩放和提交后的纹理替换，记录候选/入队/丢弃/像素字节数、恢复到清晰笔迹的延迟。若替换开销集中于同一档位反复切换，比较尺度量化、渐进补帧或有限缓存。 [相机](../../crates/rnote-engine/src/camera.rs) · [缩放提交](../../crates/rnote-engine/src/engine/mod.rs) |
| 重复几何 | 载入批量建树避免了插入前逐条线性查键。编辑时 `KeyTree::update_with_key` 仍线性找旧项。视口调度重新计算所有笔迹边界，笔迹图像生成也独立计算边界。文本 `bounds()` 会构造 Pango/Cairo 布局。短压感笔迹的边界计算与文字、SVG、PDF 页的成本不同。 | 对 `bounds` 按类型计数与采样。评估使用索引中已验证的包围盒，或为选区变换引入稳定的旧边界映射。快照、缩放、撤销、擦除和任务晚到时需验证一致性。 [索引](../../crates/rnote-engine/src/store/keytree.rs) · [文本对象](../../crates/rnote-engine/src/strokes/textstroke.rs) |
| CPU 到 GPU 的数据量 | 剩余笔迹段和视口再生创建新位图与节点，触及上传路径。平移期间保留的 `RenderComponent` 可以复用节点。`MemoryTexture` 的地址和 app 像素字节只是潜在上传计数。 | 在资源新建、替换及缓存命中时统计 `width × height × 4` 和纹理 ID，使用 ETW 核对 CPU 渲染线程、GPU 执行与呈现。如果 GPU 明确受上传限制，先拆分/节流大资源，评估图集或块缓存。 [GPUView](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/using-gpuview) |
| 主线程 | 落笔首图、末段 Cairo、纹理和节点创建、任务结果合并、绘制排序在 UI 线程。视口重建可能一次产生大量结果。队列完成并不意味着已呈现。 | 按主线程与 Rayon 分段追踪，给每帧限量的结果合并实验设置时间预算，并测首笔、丢帧、取消和过期结果。高亮层合成、PDF 与文本分别出现时再定优先级。 |

PDF 导入用后台任务生成位图或 SVG 页，再在 UI 路径作为文档层笔迹插入。它和已有 PDF 页的平移、缩放是不同负载。导入报告要同时记录页数、布局、裁剪框/旋转、位图或矢量模式与首个可用帧。 [PDF 导入](../../crates/rnote-engine/src/engine/import.rs)

## GPU 决策与下一步

保留 GTK/GSK 做呈现。100,000 条合成笔迹中，一次热缓存调度的 CPU 中位耗时为 11.685 毫秒，足以把 **全量视口扫描** 列为第一候选。先用 R-tree 查询可见候选，并用已分配缓存和在途任务键维护回收。验收覆盖视口跳转、缩放、撤销和移动中的对象。用帧级追踪决定第二个原型是保留静态内容节点、复用背景纹理，还是给主线程末段栅格与结果合并分配每帧预算。以真实 P95/P99、内存、首笔延迟和画面对照验收。若追踪显示 GPU 合成或纹理上传持续超预算，再在隔离实验里比较 GSK 上的合成优化与小范围 wgpu/Direct3D 原型。 [调度实测](performance-lab.md#渲染侧)

## 第三阶段跟进

[第三阶段对照](viewport-optimization.md) 记录了后续的实际调度改动、受控实验和原始样本。本页的全量扫描描述对应优化前版本。
