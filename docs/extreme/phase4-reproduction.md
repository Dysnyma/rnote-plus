# 第四阶段的复现步骤

在 Windows 11 x64 的项目根目录运行。使用本项目现有的 UCRT64、GNU Rust 1.100.1、Python 3.12 和 psutil。先按[构建说明](compatibility.md)配置 Meson 输出和分发运行时，再按[第二阶段](realtime-benchmark.md)准备夹具。输入哈希沿用[上一阶段](lab/results/2026-12-14/fixtures.sha256)。原始观测按首批测量日期归档在 [2026-12-26](lab/results/2026-12-26)。

## 从已提交数据复核

只需 Python 3.12 标准库。运行 `python -B docs/extreme/lab/check_phase4.py` 复算首笔中位数、范围、GTK 分位数和 60 Hz 超预算比例，并检查重复次数、帧序列、输入点数、几何与像素摘要、窗口还原位置。可传入本次重新导出的目录代替默认归档。统计表基于实际采样，不要求复跑的时间逐位相同。

## 建立独立环境

使用一份新的工作目录或事先保留原有 `_mesonbuild/phase4` 实验目录。脚本从 Git 归档提取源代码，只把测试驱动注入归档副本。复跑会跳过已成功的同名样本，更改版本时务必改标签和结果目录。实验结束后保留 JSON、日志与旧二进制。不同组依次执行，禁止一边编译一边采样，检查各命令退出值。

```powershell
$py = (Get-Command python).Source
$lab = 'docs/extreme/lab'
$env:PYTHONUTF8 = '1'
$env:PYTHONDONTWRITEBYTECODE = '1'
$ucrt = Join-Path $PWD '.local-tools/msys64/ucrt64/bin'
$rust = Join-Path $PWD '.local-tools/rustup/toolchains/1.100-x86_64-pc-windows-gnu/bin'
$env:PATH = "$ucrt;$rust;$env:PATH"
$env:CARGO_HOME = Join-Path $PWD '_mesonbuild/cargo-home'
$env:LIBCLANG_PATH = $ucrt
$env:MSYSTEM_PREFIX = (Resolve-Path .local-tools/msys64/ucrt64).Path.Replace('\','/')
$env:CARGO_BUILD_JOBS = '2'
$env:CARGO_NET_OFFLINE = 'true'
$env:RNOTE_FIXTURES = (Get-Item _mesonbuild/rendering-fixtures-validated-*).FullName
& $py "$lab/latency.py" build original 5e2d3509
& $py "$lab/latency.py" build text 75d92963
& $py "$lab/latency.py" build new 8414e030
& $py "$lab/latency.py" build resources 8414e030
& $py "$lab/gui_build.py" old 5e2d3509
& $py "$lab/gui_build.py" new 8414e030
```

本轮 A/B 均为 Release、opt-level 3、16 个代码生成单元、关闭 LTO 和调试信息。目的是控制 Windows 链接时的内存峰值。上一阶段默认 fat LTO 的历史绝对数值只用来定位问题，不与本轮直接计算加速比。

## GTK

运行前检查笔记本内屏已连接。该驱动调用 CreateDesktopW 创建新桌面，只为专用进程设置桌面，绝不调用 SwitchDesktop。程序只在临时目录打开笔迹夹具副本。配置、缓存、应用数据和 DBus 隔离。脚本只操作所属进程窗口，不注入全局键鼠事件。每个进程按 480 个 GTK 帧运行，成功后测试进程退出，不保存回放笔迹。windows 参数在回放前增加窗口检查。

```powershell
& $py "$lab/gui.py" gui 5 1000,100000 old new new:on
& $py "$lab/gui.py" window 1 1000 old:windows new:windows
& $py "$lab/latency_report.py" gui _mesonbuild/phase4/export gui
```

## 引擎

```powershell
& $py "$lab/latency.py" run init 5 0 init original
& $py "$lab/latency.py" run first 10 100000,500000 cold+coldpen+pen+cow original new
& $py "$lab/latency.py" run first 5 100000,500000 cold+coldpen+pen+cow text
& $py "$lab/latency.py" run first 10 0,1000,10000 cold+coldpen+pen+cow original new
& $py "$lab/latency.py" run ops 5 1000,10000,100000,500000 add+move+delete+erase+undo+redo+pan+zoom original new
& $py "$lab/latency.py" run media 5 0 pdf original new
& $py "$lab/latency.py" run media 5 10000 mixed original new
& $py "$lab/latency.py" run media 5 100000 dense original new
& $py "$lab/latency.py" run media 5 100000 overlap original new
& $py "$lab/latency.py" run media 5 1000,10000,100000 save original new
& $py "$lab/latency.py" run million 5 1000000 cold+pen+pan+zoom new
& $py "$lab/latency.py" run resdata 5 100000,500000 history resources
& $py "$lab/latency.py" run resdata 5 0 pdf resources
& $py "$lab/latency.py" run resdata 5 10000 mixed resources
& $py "$lab/latency_report.py" engine _mesonbuild/phase4/export init first ops media million resdata
```

每次正式运行前检查空闲内存和 CPU，100 万条至少留出 6,500 MiB，50 万条至少 4,500 MiB。子进程剩余系统可用内存低于 900 MiB 或超出 240 秒时结束测试进程，保留失败日志，不强制清理工作集。1,000 和 10,000 条小样本使用低于 45% 的同一 CPU 启动门槛。系统未锁频，用户软件照常运行。

单独运行的 init 会输出两轮线程池、文字上下文和栅格时间。归档中的五个 init 样本在 process.jsonl 的 initial 组中。初步定位组 initial 和 cold 另保留在原始记录中。initial 使用提交 eb646aac 的驱动，cold 在其后加入图像摘要和每操作重新导入的独立快照。两个预实验均使用实时时间送入笔迹，允许轨迹随执行速度变化，仅用于问题定位。正式组按固定间隔构造输入事件并保留路径摘要。基线为 original，text 只修改文字对象的初始化，new 包含边界优化和监视器。实验归档中的 base 和 lazy 分别为前两者的预实验标签。
