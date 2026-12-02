# 在 Windows x64 构建 Rnote Plus

## 开发环境

使用 MSYS2 的 UCRT64 终端。Meson 查找 GLib/GIO ≥ 2.88、Cairo ≥ 1.18、GTK ≥ 4.22、Libadwaita ≥ 1.9 和 AppStream ≥ 1.0。Windows CI 使用 Rust 1.100 GNU 工具链，生成安装器需要 Inno Setup 6。完整包名在 [justfile](../justfile) 的 `prerequisites-win` 配方中。

先检查现有工具。需要独立环境时，将 [MSYS2 官方 x86_64 基础包](https://github.com/msys2/msys2-installer/releases) 和 [Inno Setup 6.4.3](https://github.com/jrsoftware/issrc/releases/tag/is-6_4_3) 校验后分别展开到项目内的 `.local-tools/msys64` 和 `.local-tools/inno`。Inno Setup 支持 `/PORTABLE=1 /CURRENTUSER /DIR=<绝对路径>`。项目已忽略 `.local-tools` 和 `_mesonbuild`。

新检出时，在支持符号链接的目录运行以下命令。已有工作区可直接切换到 `dev`。

```powershell
git clone -c core.symlinks=true -b dev https://github.com/Dysnyma/rnote-plus.git
cd rnote-plus
git submodule update --init --recursive
Get-Item crates/rnote-ui/po/zh_CN.po | Select-Object LinkType,Target
```

如已安装 Rustup，可在仓库根目录的 PowerShell 会话中安装项目专用 GNU 工具链。完成后从同一目录打开 UCRT64。

```powershell
$env:RUSTUP_HOME = Join-Path $PWD '.local-tools/rustup'
$env:CARGO_HOME = Join-Path $PWD '.local-tools/cargo'
rustup toolchain install 1.100-x86_64-pc-windows-gnu --profile minimal --no-self-update
$env:MSYSTEM = 'UCRT64'
$env:CHERE_INVOKING = '1'
& ./.local-tools/msys64/usr/bin/bash.exe --login -i
```

首次初始化这个 MSYS2 环境时，先执行 `pacman -Syu`。如果核心更新关闭终端，再打开同一 UCRT64 会话并重复更新。然后安装构建依赖。

```bash
pacman -S --needed just
just prerequisites-win
```

## 编译、测试和运行

以下命令在仓库根目录的 UCRT64 中执行。UCRT64 的程序目录需位于 Rust 目录之前，使 GCC 能加载匹配的 DLL。使用已存在的工具链时，按实际位置调整路径。这里的安装前缀是项目专用 UCRT64。

```bash
export PATH="/ucrt64/bin:$PWD/.local-tools/rustup/toolchains/1.100-x86_64-pc-windows-gnu/bin:$PWD/.local-tools/inno:$PATH"
export LIBCLANG_PATH="$(cygpath -m /ucrt64/bin)"
prefix="$(cygpath -m /ucrt64)"
meson setup --prefix="$prefix" -Dwin-build-environment-path="$prefix" _mesonbuild
meson compile -C _mesonbuild
meson test -C _mesonbuild --print-errorlogs
_mesonbuild/rnote-plus-cli.exe test misc/file-tests/*.rnote
meson install -C _mesonbuild
/ucrt64/bin/rnote-plus.exe
```

`meson install` 将程序、翻译、图标、声音和 Schema 放入该前缀。直接从构建目录双击 EXE 时，所需 DLL 与资源可能不在搜索路径上。调试构建可在 Meson setup 时使用 `-Dprofile=devel`。Meson 会将生成的 `config.rs` 写入源码目录，同一检出应依次构建不同 profile。

## 生成安装包

```bash
meson compile -C _mesonbuild rnote-plus-gmo
meson compile -C _mesonbuild build-installer
```

默认产物为 `_mesonbuild/rnote-plus-win-installer.exe`。运行安装包后可在开始菜单打开 Rnote Plus。安装器默认不注册文件关联。勾选 “List Rnote Plus in Open with for .rnote files” 后，Windows 使用独立 ProgID 登记候选打开方式。要更改默认文档处理程序，由用户在 Windows 中选择。

## Windows 文件位置

| 用途 | 默认位置 |
| --- | --- |
| 程序 | 安装目录的 `bin/rnote-plus.exe` |
| 安装资源 | 安装目录的 `share/rnote-plus`，编译后的 Schema 在 `share/glib-2.0/schemas` |
| 用户设置 | `%LOCALAPPDATA%/rnote-plus/settings.ini`。设置了 `XDG_CONFIG_HOME` 时以该目录为根 |
| 缓存与恢复草稿 | `%USERPROFILE%/.cache/rnote-plus/drafts`。设置了 `XDG_CACHE_HOME` 时以该目录为根，devel 在 `rnote-plus/devel/drafts` 下 |
| 已保存文档 | 用户选择的位置。原子保存会在目标文件的父目录创建临时文件 |

应用、GSettings、Windows 任务栏和安装器均使用 `io.github.dysnyma.rnoteplus`。开发 profile 在标识末尾加 `.Devel`。Windows 设置文件中的两个 profile 使用不同的 GSettings 路径。

## 共存验收

1. 记录原版的安装位置、当前默认打开方式及一项容易识别的设置。安装 Plus 到单独的 Rnote Plus 目录。
2. 同时启动两者，核对窗口标题、任务栏和“关于”对话框。在 Plus 内调整设置，关闭并重开，确认修改已保存；随后检查原版设置。
3. 复制一个原有 `.rnote` 文件。用 Plus 打开副本，绘制一笔并保存，关闭后重开核对笔迹；使用原版验证其版本支持的文件。压感需用真实数位笔测试。
4. 在 Plus 新建无标题文档，启用自动保存后检查 `rnote-plus/drafts`。草稿恢复请使用测试用户或临时配置目录，避免打断实际笔记。
5. 在测试用户下卸载 Plus，核对原版程序、打开方式和快捷方式。反向卸载测试应在另一个测试账户或虚拟机中进行。
