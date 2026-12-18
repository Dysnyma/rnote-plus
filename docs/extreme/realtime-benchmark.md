# 实时性能测试方案

当前可运行的是确定性输入生成器及 Release 版无界面探针。无界面探针直接调用视口再生调度，记录已经预热、没有新笔迹需要栅格化时一次内容更新的 CPU 耗时。真实呈现帧、GPU 占用和输入到显示的时间需要下述捕获。实验阶段没有取得这些显示指标。

当前环境的 UCRT64 GTK 为 4.24.2，WPR 与 WPA 已可用，PresentMon 未在命令路径中发现。默认采样不启动系统级跟踪。

## 固定场景

从仓库根目录运行。每个指定目录须为新目录，生成器会报告文件哈希。

```powershell
python docs/extreme/lab/fixtures.py _mesonbuild/rendering-fixtures/spread
python docs/extreme/lab/fixtures.py _mesonbuild/rendering-fixtures/dense --dense --strokes 100000
$cli = '_mesonbuild/extreme-preview/win-runtime/bin/rnote-plus-extreme-cli.exe'
$output = '_mesonbuild/rendering-fixtures/spread/spread-10000.rnote'
if (Test-Path -LiteralPath $output) { throw 'Choose a fresh output path' }
New-Item -ItemType File $output -ErrorAction Stop | Out-Null
& $cli import $output `
  -i _mesonbuild/rendering-fixtures/spread/spread-10000.xopp --xopp-dpi 72
```

按相同方法把所需的 `.xopp` 转成 `.rnote`，一次转换后保留文件和哈希。场景中的笔迹坐标与帧轨迹都使用文档坐标。窗口客户区尽量统一为 960×720 GTK 逻辑像素，记录实际客户区、显示比例、显示适配器与刷新率。固定初始相机和页面配置。

已用现有实验版 CLI 导入分散的 1,000、10,000、100,000 条和密集的 100,000 条夹具，并逐份核对 `.rnote` 中的笔迹计数。生成的 PDF 有 240 页、31,413,997 字节，其中 40 页旋转 90°。PyMuPDF 已逐页核对文本和位图，并对第 1、4 和 240 页执行栅格化检查。该检查验证夹具，应用的 PDF 导入耗时与标注位置仍需按场景采集。

| 场景 | 负载与输入 |
| --- | --- |
| 分散 1,000／10,000／100,000 条 | 相同短笔迹及固定列数，增加离屏行。在 100% 缩放下沿相机 x 轴以 240 文档单位/秒往返 2,400 单位，起始位置 y=0。另测 y 轴往返，按场景高度限制端点。每次记录真实可见笔迹数。 |
| 固定相机、密集 100,000 条静态对象 | 密集场景在可见区重复布置。先无输入测空闲，再按固定轨迹加入一条活动笔迹。脚本通过测试应用内部事件入口回放 Down、Move、Up，固定采样间隔和压力曲线，每轮恢复同一源副本。另测少量选区移动和荧光笔负载。 |
| 大 PDF | 默认 240 页，不同页面尺寸、非零 CropBox、部分 90° 旋转、文本、短矢量形状和每页独立位图。分别测试矢量与位图导入、第一页可用时间、页间平移和添加笔迹。记录 PDF 页/标注的位置与裁剪正确性。 |
| 缩放 | 以窗口中心为锚，100% → 200% → 100% 往返，转换阶段各 2 秒，端点静置各 1 秒。分别统计临时变换和永久缩放后的首个清晰帧及稳定时间，对比 1,000 和 100,000 条以及 PDF。 |

测试驱动复用 `camera_set_offset`、相机缩放入口和 `Engine::handle_pen_event`。通过本地测试应用注入确定性事件，当前方案不需要控制用户的鼠标。真实数位笔的 OS 采样、屏幕显示和压力数字化器的延迟属于单独实验。

## 容量与采集门槛

- 每个组合至少 5 轮。启动且图像稳定后预热 10 秒，采集 30 秒连续运动。单独记录空闲、变速、首次及重新进入视口。单轮少于 1,000 个有效呈现间隔时延长采样或标注低样本数。按轮报告样本数、均值、P95、P99（最近秩）、最大值、丢帧和帧跨度。记录测试开始前及窗口遮挡和 GPU 回退时的状态。
- 画布使用笔记本内屏对应的独立测试环境。允许在永不切换的隐藏桌面做 CPU、建图或初始化探针。如果隐藏窗口没有实际显示时间，只报告这部分指标。为可见帧数据安排单独的内屏测试窗口和确认过的采集环境。截图或注入也只作用于实验进程和合成文档。
- 先关闭本项目的构建与基准任务，读出当前电源模式和插电状态，固定分辨率、刷新率、桌面 DPI 和渲染器，同场景采用同一测试程序和进程优先级。同步记录前台可见性和 renderer。若 GTK 自动回退，保留单独一组。

| 指标 | 采集和限制 |
| --- | --- |
| 呈现平均帧时间、P95、P99 | 用 `GdkFrameClock` 的帧计数关联 `GdkFrameTimings`，等待 timing 完整，使用相邻有效呈现时间之差。`get_presentation_time()` 返回 0 时该帧没有可用的显示时间。帧时钟 tick 和 predicted time 作为另外的数据。可用 PresentMon 对相同 PID、窗口和 backend 验证，并分别计数 dropped、未显示和缺失样本。 [GDK FrameClock](https://docs.gtk.org/gdk4/class.FrameClock.html) · [呈现时间](https://docs.gtk.org/gdk4/method.FrameTimings.get_presentation_time.html) · [PresentMon](https://github.com/GameTechDev/PresentMon) |
| 应用 CPU、主线程和工作线程 | 分段记录输入、末段 Cairo、调度、worker 栅格、UI 合并、snapshot 和完整呈现。进程 CPU 时间除以墙钟和逻辑处理器数得到整机口径占比。额外记录 UI 线程的毫秒数与任务频次。 |
| GPU 占用、上传 | 采集对应 PID 的 GPU 引擎 busy 时间、适配器、GPU 队列和内存事件，按 3D/复制引擎分别报告。缺少 provider 或权限时标为不可用。可用 GPUView/WPA 对齐 Windows ETW 的 CPU、GPU 和呈现。Vulkan/OpenGL 后端某些 PresentMon 字段可能缺失或定义有差异。应用内部的创建纹理像素字节只作为代理量。 [GPUView](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/using-gpuview) · [PresentMon 的已知限制](https://github.com/GameTechDev/PresentMon) |
| 内存 | 采样进程工作集、私有字节与峰值，分别标记加载前、预热后、场景峰值及离开视口后。可获取时额外记录 GPU 驻留内存。值缺失时保留为空。 |
| 新增笔迹响应时间 | 在入口分配递增的笔事件序号，沿几何/缓存更新、快照、呈现携带最后可见序号。分别报事件到首个包含它的快照，以及事件到经验证的呈现。如果需要物理笔尖到像素延迟，使用独立高速摄影或硬件时间戳交叉验证。 |

采样文件按 `commit, scenario, run, backend, adapter, display, frame_id, monotonic_timestamp, kind, value, unit` 保存。用同一单调时间轴关联主线程阶段、worker 和呈现，原始缺失值用空字段表示。对呈现间隔、快照构造时间、输入到快照和输入到可见分别报告分布。应用端计数先以固定大小缓冲记录，退出场景后再落盘，以减少每帧 I/O 干扰。

渲染和交互原型合并门槛为重复出现的 P95/P99 或响应时间改善，同时没有明显的常驻/峰值内存上涨、首笔回退或绘制顺序、混合、裁剪的结果差异。首轮对照使用现有 Windows Vulkan/GSK 实现与一个明确的单因素原型。

## 第三阶段跟进

[第三阶段对照](viewport-optimization.md) 记录了后续的实际调度改动、受控实验和原始样本。本页的全量扫描描述对应优化前版本。
