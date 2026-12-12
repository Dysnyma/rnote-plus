# Rnote Plus Extreme Preview

Rnote Plus 极端预览版从 Rnote Plus 的 `dev` 分出，用于验证有实际收益的性能优化和新功能。实验的设计、基准与回归结果收录在 [极端预览版文档](docs/extreme/README.md)。Rnote Plus 由 Dysnyma 维护，派生自 [Rnote](https://github.com/flxzt/rnote)。

## 当前阶段

Windows 程序名为 `rnote-plus-extreme.exe`，命令行工具为 `rnote-plus-extreme-cli.exe`。文档沿用 `.rnote` 格式。第一项实验优化大文档加载时的笔迹空间索引构建，见 [实验记录](docs/extreme/experiments.md)。

## 构建和运行

Windows x64 使用 MSYS2 UCRT64、Rust GNU 和 Meson。安装器使用 Inno Setup 6。实验版的 [Windows 构建和共存说明](docs/extreme/compatibility.md) 与 [其他构建方式](BUILDING.md) 可用于本地复现。

## 开发分支

`extreme-preview` 保存独立实验。`main` 保存稳定基线，常规修改提交到 `dev`。项目问题请提交至 [Rnote Plus](https://github.com/Dysnyma/rnote-plus/issues)。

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
