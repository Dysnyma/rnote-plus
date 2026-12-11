# Windows 主窗口与验收记录

2026-12-11 补充了点击工具栏后最大化窗口缩小问题的复现、修复及复测结果，详见 [工具栏布局尺寸核查](windows-toolbar-size.md)。

## 设计

测试基线为第一阶段的 Rnote Plus 0.15.0，工具链为 GTK/GDK 4.24.2、Libadwaita 1.10.0、Rust GNU 1.100.1。主窗口继续使用 AdwApplicationWindow。Windows 在绘图工具栏上方提供系统标题栏，左右侧栏的 AdwHeaderBar 均隐藏重复的系统按钮。其他平台沿用 Adwaita 装饰。

在父类 realize 创建 surface 后，为当前 GdkToplevel 启用系统装饰；GTK 客户区关闭自绘装饰，避免 GTK 的 12 像素 resize gutter 与系统缩放边框叠加。每个新 surface 均走这一生命周期。工作区最大化范围、系统菜单、全屏切换和窗口销毁交由 GTK/GDK 与 Windows 处理。界面字体同步监听 WM_DPICHANGED，所有消息仍交给原来的窗口处理程序。

原 Windows 样式来自上游提交 `0a4274b9`。该提交说明启用 DirectComposition 是为避免笔迹显示为粉色块，负边距用于补偿自绘阴影。本次保留 Vulkan 和 DirectComposition。对照实验仅调整 CSS，重置边距、填充及边框后，负最小尺寸警告消失，最大化按钮区域仍返回 HTCLIENT。

在 650sp 以下，折叠侧栏的最小宽度从 500 降到 360。侧栏整体使用支持横向滚动的视口，侧栏内的文件和设置列表仍各自处理纵向滚动。对照实验中，仅调整断点或加宽窗口仍会在状态转换时按 38 或 97 像素测量最小宽度为 326 的视图。给整个侧栏加视口后，同一测试序列中该警告消失。

GDK 4.24.2 会把已请求最大化的 GdkToplevelLayout 的尺寸下限设为显示器工作区。调用 GTK maximize 后再用系统标题栏还原，可以出现 Windows 已报告普通状态、客户区却仍占满工作区的情况。Windows 版本在首次普通布局后只发出一次原生最大化请求，与系统标题栏走同一条状态通知路径。关闭时由窗口的普通还原矩形扣除当前 DPI 下的系统边框并换算为 GTK 尺寸。首次运行沿用模板尺寸。尺寸恢复调用只在 GTK 主线程临时读取当前 HWND。

## 上游线索

- [#1767](https://github.com/flxzt/rnote/issues/1767)、[#1171](https://github.com/flxzt/rnote/issues/1171) 都转至 [#842](https://github.com/flxzt/rnote/issues/842)。评论讨论 GPU、GTK 阴影及版本差异，不能据此认定所有设备黑边的原因相同。
- [#1460](https://github.com/flxzt/rnote/issues/1460) 涉及边缘拖动、任务切换及 FancyZones；[#796](https://github.com/flxzt/rnote/issues/796) 专指最大化按钮悬停。对应 [GTK #7216](https://gitlab.gnome.org/GNOME/gtk/-/issues/7216) 和 [GTK #5327](https://gitlab.gnome.org/GNOME/gtk/-/issues/5327) 在本次核查时仍开放。
- [#1328](https://github.com/flxzt/rnote/issues/1328) 与 [#1185](https://github.com/flxzt/rnote/issues/1185) 中的虚拟桌面问题在后续版本未能重现。[GTK #5090](https://gitlab.gnome.org/GNOME/gtk/-/issues/5090) 讨论的是全屏窗口跨显示器，两类操作应分别测试。
- 实现依据见 [GTK 窗口布局](https://github.com/GNOME/gtk/blob/4.24.2/gtk/gtkwindow.c)、[GDK Win32 style 管理](https://github.com/GNOME/gtk/blob/4.24.2/gdk/win32/gdksurface-win32.c)、[Win32 命中和尺寸消息](https://github.com/GNOME/gtk/blob/4.24.2/gdk/win32/gdkevents-win32.c)。GDK 根据 surface 装饰属性重新计算窗口样式。直接改 HWND 位标志会绕过该逻辑。

## 测试环境与方法

2026-12-04，Windows 11 26H2，构建 26300.9974。QueryDisplayConfig 标识 DISPLAY1 为笔记本内置面板，2560×1600，工作区 2560×1516。GetScaleFactorForMonitor 返回 175%，有效 DPI 为 168。GetDpiForWindow 对被测窗口返回 120。下表的客户区尺寸由感知每显示器 DPI 的外部进程读取，为物理像素。

测试进程在单独的后台 Win32 桌面运行，使用临时配置和缓存。按进程 ID 定位主窗口，将普通窗口置于内屏工作区，读取 GetWindowLongPtr、GetWindowPlacement、GetWindowRect、GetClientRect 和 DWM 扩展边框。最大化及还原使用 ShowWindowAsync；标题栏测试向经过命中验证的位置发送 WM_NCLBUTTONDBLCLK。没有切换用户正在使用的桌面或发送全局输入。该方法能测量窗口状态，不能观察前台 Shell 的 Snap 弹层。后台 PrintWindow 未捕获 Vulkan 客户区，因此该图不作黑边验收依据。

| 检查 | 第一阶段与第二阶段实测结果 |
| --- | --- |
| 正常窗口及非客户区 | 样式由 `0x14020000` 变为 `0x14cf0000`，扩展样式由 `0x200000` 变为 `0x200100`。第二阶段具备 WS_CAPTION、WS_THICKFRAME、WS_SYSMENU 以及最大化和最小化按钮位。 |
| WM_NCHITTEST | 基线标题栏右上只返回 HTCLIENT。候选返回 HTCAPTION、HTMINBUTTON、HTMAXBUTTON、HTCLOSE 和缩放边缘。系统识别最大化按钮；悬停弹层、选择分区另作交互验收。 |
| 窗口状态 | 基线和候选的 20 轮原生最大化／还原状态转换均成功。候选另通过系统标题栏双击消息的最大化及还原、最小化恢复后再次最大化。 |
| 普通尺寸与最大化重开 | 候选以 764×684 客户区普通关闭，重开为 764×684。随后最大化关闭，设置记录最大化且保留 546×489 的逻辑尺寸，重开为最大化，再还原为 764×684。 |
| 约束及警告 | 基线在内屏复现负最小宽高 -16。候选返回的 WM_GETMINMAXINFO 最小跟踪值为 548×507（消息原始单位）。GTK 及 GDK 日志确认使用 GskVulkanRenderer。 |

### a807226f 安装包与回归结果

- 最终 x64 安装包为 98,173,022 字节，SHA-256 为 `B09BCE650C5EBE7ED6FE7BCC1563151A37A637DD72302A53B894D6A9F3F18D60`。保留的第一阶段安装包 SHA-256 为 `5B3FEC1B819F4219811FDEBA16A32DF6CD2EF20AEDE7BE3BF8E1248F287F46B8`。
- Meson 的 desktop、GSettings Schema 和 AppStream 检查 3/3 通过。安装后用程序自带的 CLI 读取六份历史文档，从 v0.5.5 到 v0.15.0，全部成功。
- 最终安装版重复完成上表的 20 轮状态切换和两种重开测试。三次启动日志均确认使用 Vulkan；在本次窄窗口、最大化、还原和重开序列中，GTK/Adwaita 尺寸警告为零。
- 当前用户安装到项目专用测试位置后，原版 0.14.2 和候选分别打开 v0.14.2 文档副本，并同时保有独立窗口。卸载测试副本后，核对原版程序和 Schema 的 SHA-256、原版卸载项和文件关联打开命令，均与安装前一致。
- 单项后台输入实验观察到内屏全屏客户区 2560×1600。基线和候选均未能通过定向 F11 消息可靠退出，完整全屏往返留待前台复测。模拟后台绘图前后均为 414 条有效笔迹，本次未验证交互编辑保存。压感、平移和缩放需要实际输入。
- 待前台验证的其余项目包括黑边外观、手动拖移缩放、Win+方向键、拖边分屏、Win+Z、最大化按钮悬停弹层、Alt+Tab、任务栏、虚拟桌面及 FancyZones。跨屏及多 DPI 交互另行安排。

### 内屏前台复测与 DPI 修正

用户提供的两次截图来自不同程序。第一张对应原版 `rnote.exe`；第二张标题为 Rnote Plus，系统标题栏正常，但客户区的大部分内容缺失。位置记录没有记载按键，不能用来判断用户是否成功选择过贴靠区域。

在 175% 内屏，用同一个空白文档、同一可执行文件和相同窗口位置进行对照。默认的系统 DPI 模式报告窗口 DPI 为 120，工具栏和画布只有局部可见；换回旧版侧栏模板仍可复现。设置 `GDK_WIN32_PER_MONITOR_HIDPI=1` 后，窗口报告 168 DPI，在普通尺寸及调整大小后，顶部调色板、左侧工具、底部笔工具和画布都完整呈现。两组日志均确认使用 Vulkan。GTK 在打开显示器时读取此环境变量，因此应用在初始化 GTK 前设置它，并尊重已有 DPI 环境配置。

![175% 内屏的 Rnote Plus 客户区，顶部调色板、左侧工具和底部笔工具可见](windows-laptop-client.png)

2026-12-05，用户在 1 号笔记本内屏手动验证了两项操作。按 Win+右方向键后，窗口贴靠右半屏。拖住 Windows 标题栏到内屏顶部后，系统弹出布局条。窗口记录报告 168 DPI，右半屏可见边框为 1280×1516，也记录到宽 1024 像素的右侧分区和 1280×758 的左上分区。当前结果覆盖这块内屏。外接屏、跨屏操作和最大化按钮悬停另行验收。

用户随后反馈外接屏分屏也正常。采用每显示器 DPI 后，启动时等主窗口完成首次布局，再按当前 HWND 的 DPI 校正保存的普通尺寸。内屏测试将客户区调为 766×686，普通重开及最大化重开后还原均得到 766×686。

### 系统标题栏配色

系统标题栏使用 Adwaita 工具栏的背景和文字颜色，并跟随浅色、深色及窗口焦点状态。Windows 11 的 DWM 接口只更新颜色，系统标题栏继续提供原生窗口按钮。高对比度模式使用 Windows 自身的标题栏配色。[Microsoft DWM 窗口属性](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute)

笔记本内屏上取样验证，浅色标题栏为 `#ffffff`，深色为 `#2e2e32`，和对应的 Adwaita 工具栏色值一致。用 Libadwaita 的调试设置模拟高对比度时，DWM 恢复系统配色。配色版保有 HTMAXBUTTON 命中，后台 20 轮最大化和还原测试通过。该版本的 Snap 交互未重复前台验证。

### 界面字体与分数缩放

在这台笔记本的 175% 内屏上，截图中的同一行「New Document」可见字形高度为原版 16 像素、修复前 Plus 9 像素、修复后 Plus 16 像素。调整补足 Windows 有效 DPI 和 GDK 整数 surface 缩放之间的差值，仅作用于窗口界面字体。收到 WM_DPICHANGED 后，等 GDK 处理完窗口消息再更新字号。最终内屏测试中，系统最大化按钮仍返回 HTMAXBUTTON，20 轮最大化和还原全部通过。

## 复测命令

在仓库根目录的 UCRT64 终端执行，沿用现有构建目录和工具链。需要重新配置时，参见 [Windows 构建说明](build-win.md)。

```bash
source .local-tools/build-env.sh
meson compile -C _mesonbuild
meson test -C _mesonbuild --print-errorlogs
_mesonbuild/rnote-plus-cli.exe test misc/file-tests/*.rnote
meson compile -C _mesonbuild build-installer
```

安装产物为 `_mesonbuild/rnote-plus-win-installer.exe`。启动安装目录下的 `bin/rnote-plus.exe` 即可开始交互验收。

## 人工验收

先在笔记本内屏使用空白测试文档或副本，记录实际缩放、渲染器和操作顺序。外接屏及跨屏步骤留到单独安排的测试时间。

1. 在浅色和深色背景上观察普通窗口四边，拖标题栏移动并用四边和四角缩放。连续双击系统标题栏 20 轮；最小化后从任务栏恢复，再次最大化。
2. 用 Win+左、Win+右和拖到屏幕边缘分别分屏。按 Win+Z，再通过悬停系统最大化按钮选一个布局，均应真正占据所选区域。最窄位置检查画笔、颜色、图层/文档菜单和侧栏操作。
3. 用 Alt+Tab 往返，从任务栏恢复最小化窗口，再最大化。按 F11 进入全屏，确认标题栏和任务栏让出空间，再按一次回到原尺寸。分别在普通、最大化和全屏状态下切换虚拟桌面并返回。
4. 设置一个易辨认的普通尺寸，最大化关闭，重开并还原，再以普通状态关闭、重开。比较客户区尺寸。用真实数位笔由轻到重绘制，缩放并平移画布，检查笔迹跟随及粗细。保存副本，关闭后用 Plus 和原版分别打开并核对内容。
5. 启用 FancyZones 后，按其配置的修饰键拖入内屏分区。以后单独覆盖不同缩放的屏幕间拖动、重新最大化、还原和全屏。
6. 测试机已安装正式版 Plus 时，可在独立 Windows 测试用户下安装候选。候选沿用 Plus 的安装器 ID，同一用户下安装属于升级。回退前保存工作，使用第一阶段安装包。原版 Rnote 是独立应用。
