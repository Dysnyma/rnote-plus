# Windows 构建、兼容性与共存

| 用途 | 默认位置或标识 |
| --- | --- |
| UI、CLI | `<安装目录>/bin/rnote-plus-extreme.exe`、`rnote-plus-extreme-cli.exe` |
| 应用、任务栏、安装器、快捷方式 | `io.github.dysnyma.rnoteplus.extreme` |
| Release GSettings | `io.github.dysnyma.rnoteplus.extreme`，路径 `/io/github/dysnyma/rnoteplus/extreme/` |
| Windows 设置 | `%LOCALAPPDATA%/rnote-plus-extreme/settings.ini`，支持 `XDG_CONFIG_HOME` |
| 缓存、自动保存草稿 | `%USERPROFILE%/.cache/rnote-plus-extreme/drafts`，支持 `XDG_CACHE_HOME` |
| 打包的字体缓存 | XDG 缓存根下的 `rnote-plus-extreme/fontconfig` |
| 可选右键打开方式 | `io.github.dysnyma.rnoteplus.extreme.rnote`，安装器默认关闭 |
| 便携数据 | 便携启动器旁 `data/config`、`data/cache`、`data/local` |

`-Dprofile=devel` 在 Release 的 ID 后加 `.Devel`，GSettings 使用独立的路径，草稿在 `rnote-plus-extreme/devel/drafts` 下。Windows 安装器默认使用当前用户模式，安装路径末尾为 `Rnote Plus Extreme Preview`。安装器检查目标目录是否含有原版或普通 Plus 的主程序。CLI 可按完整路径调用；安装包无 PATH 修改任务。

文档继续使用 `.rnote`。用测试副本跨版本打开、写入及重开。极端预览版的安装和卸载不应移除个人配置、草稿和文档；同一文件由多个程序分别写入时，应为每个版本使用独立副本。

## 生成独立 Windows x64 安装包

使用 MSYS2 UCRT64、Rust 1.100 GNU 和 Inno Setup 6。依赖包见 `just prerequisites-win`。在项目已有本地工具时可运行以下命令。使用独立 Meson 输出目录，每次配置后再编译同一个检出中的应用。

```bash
source .local-tools/build-env.sh
prefix="$(cygpath -m /ucrt64)"
meson setup _mesonbuild/extreme-preview -Dwin-build-environment-path="$prefix" --prefix="$prefix"
meson compile -C _mesonbuild/extreme-preview build-windows-packages
meson test -C _mesonbuild/extreme-preview --print-errorlogs
_mesonbuild/extreme-preview/win-runtime/bin/rnote-plus-extreme-cli.exe test misc/file-tests/*.rnote
```

产物为 `rnote-plus-extreme-win-installer.exe` 与 `rnote-plus-extreme-win-portable-x64.zip`。便携包需完整解压，随后启动 `Rnote Plus Extreme Preview Portable.exe`。

2026-12-12 的内屏冒烟检查在独立隐藏桌面运行。测试窗口定位到 2560×1600、175% 缩放的笔记本内屏坐标，窗口 DPI 为 168。打开 0.14 文档副本后显示中文产品名。关闭后核对独立设置文件中的 `extreme` schema 路径和独立字体缓存，文档副本的 SHA-256 值一致。鼠标和当前可见桌面未参与测试。

Windows x64 Release 包对应代码提交 `bc1353f4`。GSettings、桌面启动条目和 AppStream 的 3 项 Meson 检查通过。用分发运行时内的 CLI 读取了六份 `.rnote` 样本，覆盖 0.5、0.6、0.9、0.14 和 0.15。便携 ZIP 的完整性检查通过，其中的 GUI 与内屏测试使用的程序哈希一致。

| 产物 | 字节 | SHA-256 |
| --- | ---: | --- |
| `rnote-plus-extreme-win-installer.exe` | 98,460,829 | `7daa2bdb49474c83beb223acf37e81e111368fd1a23d0ad22b0c9564b2c1070b` |
| `rnote-plus-extreme-win-portable-x64.zip` | 157,519,994 | `0e19d24a60e22f6472719b389c3f0f8d0ac0580a6e3d66b1b0a70c5809d8d92c` |

## 第三阶段 Windows x64 Release

本轮分发包对应应用代码 `3d46dad1`，版本号仍为 0.15.0，文件位于 `_mesonbuild/extreme-preview/`。旧版校验值见上表。请将新版 ZIP 解压到新目录，保留现有便携目录的个人数据。

| 产物 | 字节 | SHA-256 |
| --- | ---: | --- |
| `rnote-plus-extreme-win-installer.exe` | 98,919,787 | `f6563ca680ae470fa1359e8070ee055b5bf3652ccc7141a757e7621018076d7f` |
| `rnote-plus-extreme-win-portable-x64.zip` | 158,283,724 | `7475de13d5fb8029bd51095d8835f89c3113c294aa38d0cd64d7c191b559d1c3` |

Meson 的桌面条目、GSettings 与 AppStream 三项检查均通过。构建完成后在仓库根目录使用 Python 3.12 执行 [分发检查](lab/check_packages.py) 的命令为 `python docs/extreme/lab/check_packages.py`。

- 检查安装程序头和生成的 Inno 配置中的 x64 目标、独立 AppId、可执行文件名及默认关闭的关联选项。未执行安装或卸载。
- 完整检查 ZIP 条目校验和，核对便携启动器、图标、独立 GSettings 标识与路径、字体缓存。构建目录、分发运行时与 ZIP 中对应的 GUI、CLI 哈希一致。
- 临时隔离 XDG 配置和缓存。分发 CLI 在仅使用 System32 作为 PATH 时读完全部六份样本，文件哈希保持一致。为 0.15.0 的内存副本注入不支持的字段后写入临时目录，CLI 拒绝读取并指出该字段，副本字节不变。
- 没有运行新版 GUI，应用启动、手写和多版本共存需后续验证。详见[第三阶段交互报告](viewport-optimization.md)及[格式边界](document-safety.md)。

## 后续共存验收

1. 在单独 Windows 测试账户记录原版和普通 Plus 的安装、AppUserModelID、默认打开方式和设置，再把实验版安装到默认独立路径。
2. 同时打开三个应用，核对窗口和任务栏身份。调整实验版的设置并重新打开，检查写入路径和原设置。建立独立的自动保存草稿并验证恢复。
3. 在三版本分别用测试文档副本读写和重开。检查 Windows 打开方式仍使用原默认值，并验证可选的实验版 ProgID。
4. 逐个卸载，确认其他版本的应用、快捷方式和数据仍可用。保留测试日志与配置快照。

## 第四阶段 Windows x64 Release

2026-12-26，应用代码 `8414e030`，版本 0.15.0。新文件在 `_mesonbuild/extreme-preview/`。第三阶段安装程序及 ZIP 已另存到 `_mesonbuild/phase4/phase3-packages/`，两个 SHA-256 均与第三阶段记录一致。新版 ZIP 请解压到新目录，避免覆盖现有便携数据。

| 产物 | 字节 | SHA-256 |
| --- | ---: | --- |
| `rnote-plus-extreme-win-installer.exe` | 54,130,912 | `0caa68b2aeec50231e5951c8d7a4e903ddfa6097b8362cc98abcb9c34407be5e` |
| `rnote-plus-extreme-win-portable-x64.zip` | 101,809,055 | `083581c3b0e5ad877c796a14a99ca6a79c24b1c5a101a14c7b3676840fc5c7c1` |

按本文前面的步骤准备 Meson。为控制链接内存并与[本轮对照实验](phase4-reproduction.md)一致，在 UCRT64 中设置以下变量后构建。关闭 LTO 和调试信息会影响包体积和生成代码，勿将不同构建参数的包体积变化归因于引擎优化。

```bash
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_BUILD_JOBS=2
meson compile -C _mesonbuild/extreme-preview -j 1 build-windows-packages
meson test -C _mesonbuild/extreme-preview --no-rebuild --print-errorlogs
```

使用 Windows Python 3.12 在仓库根目录复核分发包。确保已有产物备份后再重新构建。

```powershell
python -B docs/extreme/lab/check_packages.py
python -B docs/extreme/lab/verify_payload.py
```

- Meson 的桌面条目、GSettings 和 AppStream 三项检查通过。[分发检查](lab/check_packages.py)确认程序与构建输出一致，验证 ZIP 全部 CRC、应用标识、缓存路径和安装器默认选项。分发版 CLI 读取六份历史夹具，原始文件哈希不变。未知快照字段的副本被拒绝且保持不变。
- [额外校验](lab/verify_payload.py)确认 GUI 与 CLI 的 PE 架构为 x64，GUI 含性能导出动作。便携包的 1,170 个运行时文件逐一匹配分发目录的 SHA-256。当前 Inno Setup 6.4 单一 LZMA2 数据流解压到结尾，共 250,222,339 字节，与目录总大小一致。安装器可能变换指令编码，这项检查只验证流与总大小。未运行安装器、修改文件关联或执行卸载。
- 分发 GUI 在独立隐藏桌面内屏坐标打开 0.14.2 副本。窗口 DPI 168，标题包含中文产品名。关闭后检查设置路径、字体缓存均隔离，副本 SHA-256 不变。
