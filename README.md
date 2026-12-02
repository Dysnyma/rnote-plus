# Rnote Plus

Rnote Plus 是 [Rnote](https://github.com/flxzt/rnote) 的非官方衍生项目，由 Dysnyma 维护。开发重点是 Windows 上的窗口管理和手写体验。绘图引擎、压感、画布、文档管理和原有图标来自 Felix Zwettler 与 Rnote 贡献者。项目沿用 Rust、GTK4、Libadwaita、Cargo 和 Meson。

## 当前阶段

第一阶段建立独立的程序、配置和安装身份。Windows 程序名为 `rnote-plus.exe`，命令行工具为 `rnote-plus-cli.exe`。原生文档仍使用 `.rnote` 格式。不同上游版本的格式兼容性以实际文档测试为准。后续窗口和手写改进记录于 [ROADMAP.md](ROADMAP.md)。

## 构建和运行

Windows x64 使用 MSYS2 UCRT64、Rust GNU 和 Meson。安装器使用 Inno Setup 6。首次构建见 [Windows 依赖、构建、运行和验收步骤](docs/build-win.md)，其他 Meson 和 Flatpak 构建方式见 [BUILDING.md](BUILDING.md)。

## 开发分支

`main` 保存稳定基线，日常修改提交到 `dev`。从 `upstream` 跟踪原始 Rnote，通过 `origin` 发布本项目。项目问题请提交至 [Rnote Plus](https://github.com/Dysnyma/rnote-plus/issues)。

## 许可证与致谢

沿用原项目的 GPL-3.0-or-later 许可证。原作者及贡献者见 [AUTHORS](AUTHORS)，许可证全文见 [LICENSE](LICENSE)。

    Copyright (C) 2023  The Rnote Authors

    This program is free software: you can redistribute it and/or modify
    it under the terms of the GNU General Public License as published by
    the Free Software Foundation, either version 3 of the License, or
    (at your option) any later version.

    This program is distributed in the hope that it will be useful,
    but WITHOUT ANY WARRANTY; without even the implied warranty of
    MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
    GNU General Public License for more details.

    You should have received a copy of the GNU General Public License
    along with this program.  If not, see <https://www.gnu.org/licenses/>.

## Credits

- A huge thanks to the contributors, translators and to all that donated. You are the ones that help keep the project going!
- [Freesound](https://freesound.org/) is the source for the pen sounds. The individual sounds are credited in [音效署名](crates/rnote-engine/data/sounds/LICENSES.md)
- [Rough.js](https://roughjs.com/) provides the algorithms for implementation of Rnote's rough shapes.
- [Pizarra](https://pizarra.categulario.xyz/en/) is an innovative drawing app with advanced shaping and featuring an infinite zoom. It is a great inspiration of the architecture of Rnote. Go check it out!
