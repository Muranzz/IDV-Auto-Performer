# IDV Auto Performer

<div align="center">
  <img src="assets/icon.png" alt="IDV Auto Performer" width="112" />
  <h1>IDV Auto Performer</h1>
  <p><strong>第五人格演奏助手</strong> · 把简谱交给它，在《第五人格》里自动弹给你听</p>

  <p>
    <a href="https://github.com/Muranzz/IDV-Auto-Performer/releases/latest"><img src="https://img.shields.io/github/v/release/Muranzz/IDV-Auto-Performer?style=flat-square&amp;color=e0a33a&amp;label=release" alt="Release" /></a>
    <img src="https://img.shields.io/badge/platform-Windows-4b8dd8?style=flat-square" alt="Platform" />
    <img src="https://img.shields.io/badge/Rust-1.80%2B-000000?style=flat-square&amp;logo=rust&amp;logoColor=white" alt="Rust" />
    <a href="LICENSE"><img src="https://img.shields.io/github/license/Muranzz/IDV-Auto-Performer?style=flat-square&amp;color=3da639" alt="License" /></a>
    <a href="https://github.com/Muranzz/IDV-Auto-Performer/stargazers"><img src="https://img.shields.io/github/stars/Muranzz/IDV-Auto-Performer?style=flat-square&amp;color=333333&amp;logo=github" alt="Stars" /></a>
  </p>

  <p>
    <a href="https://github.com/Muranzz/IDV-Auto-Performer/releases/latest/download/IDV-Auto-Performer.exe"><b>⬇️ 下载最新版</b></a>
    &nbsp;·&nbsp;
    <a href="assets/changes.md">更新日志</a>
    &nbsp;·&nbsp;
    <a href="https://github.com/Muranzz/IDV-Auto-Performer/issues">问题反馈</a>
  </p>
</div>

---

> **IDV Auto Performer（第五人格演奏助手）** 是一个面向《第五人格》（Identity V）的简谱自动演奏工具：读取简谱（数字谱），解析成 MIDI 时间线，再按《第五人格》完整 36 键布局（21 白键 + 15 黑键）自动按键。
>
> 项目仓库：<https://github.com/Muranzz/IDV-Auto-Performer>（Release 附件同时作为软件内置自动更新的更新源）

## 目录

- [功能亮点](#功能亮点)
- [快速开始](#快速开始)
- [第五人格 36 键布局](#第五人格-36-键布局)
- [简谱语法](#简谱语法)
- [设置面板与 setting.ini](#设置面板与-settingini)
- [命令行与自动化](#命令行与自动化)
- [项目结构](#项目结构)
- [构建与测试](#构建与测试)
- [发布新版本](#发布新版本)
- [更新日志](#更新日志)
- [许可与致谢](#许可与致谢)

---

## 功能亮点

- 🎹 **完整的第五人格 36 键布局**：低音、中音、高音各 7 个白键，加上 15 个黑键，全部直接映射，共 36 个音（MIDI 48–83）。
- ▶️ **自动演奏**：按 `F9` 或点击「播放」开始；自动查找 `dwrg.exe`（第五人格）窗口，切换到前台后演奏；`F10` 暂停 / 继续（暂停时自动松开全部按键），`F8` 停止。
- 🎼 **长按与和弦**：按键时长与音符时值一致；和弦内音符同时按下，支持和弦 `(...)`、连音 `{...}` 与琶音 `~`。
- 📂 **谱面管理**：递归扫描乐谱文件夹，支持文件夹导入、搜索、收藏置顶，兼容 `.txt` 简谱与 `.dms` 加密谱面。
- 🔊 **试听**：通过内置 MIDI 输出设备试听谱面（不要求安装《第五人格》）；无 MIDI 输出设备时仍可正常自动演奏。
- 🌐 **全局模式**：可向当前前台窗口发送按键，不要求目标窗口为《第五人格》；非全局模式下失焦立即停止并松开所有按键。
- 🔐 **加密发布**：可将谱面导出为 `.dms` 加密文件（拒绝超过 65535 字节的谱面，同名发布不覆盖）。`.dms` 两段内容均按原版 DoMiSo 的 UTF-16LE 字节保存与读取，可与原版互读，也兼容旧版本程序生成的 UTF-8 编码 `.dms`。
- 🔄 **自动更新**：每日从本仓库的 GitHub Releases 检查新版本（读取 `tag_name` 与更新包附件的 SHA-256 digest）；下载时按「GitHub 直连 → 内置国内代理线路」依次回退，任一线路内容与 GitHub API 提供的 SHA-256 不一致即自动切换下一条，全部失败则放弃安装。也可在 `setting.ini` 配置自定义 `feed` 或 `proxy` 覆盖默认行为。
- 🪟 **系统托盘与关闭行为**：设置中可选择关闭主窗口时「最小化到托盘」（默认）或「直接退出程序」；托盘菜单的窗口项随主窗口状态动态切换为「显示主窗口」/「隐藏到托盘」，主窗口已显示时不会重复打开窗口；同一时间仅运行一个实例，重复启动会唤出已有主窗口。
- 📌 **窗口外观与置顶**：主窗口圆角并带柔和投影；标题栏「置顶」按钮是可开关的置顶开关，默认关闭，开启后主窗口始终位于其他窗口之上，再次点击即取消。
- 🔤 **内置字体**：程序内嵌「华康POP1体W5-简体」，界面全部文字（标题、按钮、列表、设置、提示、编辑器）统一使用该字体，无需在系统中安装。

---

## 快速开始

1. 从 [Releases](https://github.com/Muranzz/IDV-Auto-Performer/releases/latest) 下载 `IDV-Auto-Performer.exe` 并启动（首次运行可能需要管理员权限；也可在设置中开启「非管理员模式」仅用于编辑和试听）。
2. 在主界面选择或导入简谱文件（`.txt` / `.dms`）。
3. 打开《第五人格》，进入可演奏乐器的界面。
4. 按 `F9` 或点击「播放」开始自动演奏；按 `F10` 暂停 / 继续。

主界面顶部显示当前软件名与版本，状态栏显示「拍数 · 适配音符数/总音符数 · 适配百分比」以及当前键位：

```text
第五人格 · 36 键（21 白键 + 15 黑键）
```

### 快捷键

| 按键 | 作用 |
| :---: | --- |
| `F8` | 停止自动演奏 |
| `F9` | 开始 / 停止自动演奏 |
| `F10` | 暂停 / 继续自动演奏 |

### 系统托盘

- 托盘菜单提供试听、暂停、停止、打开乐谱文件夹、GitHub 主页与更新历史。
- 窗口项随主窗口状态在「显示主窗口」与「隐藏到托盘」之间切换。
- 关闭主窗口时是最小化到托盘还是直接退出，可在设置面板中选择。

---

## 第五人格 36 键布局

| 音区 | 白键（7 个） | 黑键（5 个） |
| :---: | :--- | :--- |
| 低音 | `,` `.` `/` `I` `O` `P` `[` | `L` `;` `9` `0` `-` |
| 中音 | `Z` `X` `C` `V` `B` `N` `M` | `S` `D` `G` `H` `J` |
| 高音 | `Q` `W` `E` `R` `T` `Y` `U` | `2` `3` `5` `6` `7` |

- 共 **21 个白键 + 15 个黑键 = 36 键**，覆盖 MIDI 48（C3）到 83（B5）的全部半音。
- 全部音符按音高直接映射到对应按键，不再有忽略 / 降低 / 升高 / 智能升降等黑键处理模式。
- 超出 48–83 范围的音高不会被错误地吸附到边缘按键，也不会回绕 MIDI 八度；它们保留时值、跳过按键、不计入适配数。
- 低音 7 为左中括号 `[`；低音 6# / 高音 7 等 `;`、`-`、`,`、`.`、`/` 按键按扫描码发送。

---

## 简谱语法

| 语法 | 说明 |
| --- | --- |
| **速度** | `bpm=120`（只在 `30 < bpm < 600` 时生效，默认 80）。 |
| **调号** | `1=C`、`1=F#`、`1=G`、`1=D5` 等，按 `midi_data.ahk` 的音高表确定 `1` 的 MIDI 音高。 |
| **音符** | `1`–`7`；`+` / `-` 每级升 / 降八度；`#` / `b` 为升降半音（如 `1#`、`3b`、`+4#`）。`0` 与原版一致按基准音处理。 |
| **时值** | 默认一拍；`/` 减半（可叠加，如 `//`），`-` 加一拍（可叠加），`.` 增加前一段的一半（可叠加）。也可组合为 `1/-`、`3--` 等。 |
| **和弦** | `( 1 3 5 )`，时值取和弦内最长音，括号后可追加时值修饰，如 `( 1 3 5 )--`。 |
| **连音** | `{ 1 3 5 }`，把括号内各音时值按比例压缩到总时值内。 |
| **琶音** | `~3--`，同一组琶音内每个音符依次延迟 40 ms 并相应缩短时值。 |
| **回退** | `rollback=2`，把时间轴回退指定拍数（用于重复段落），超出起点时归零。 |
| **分隔线** | 包含 `======` 的行之后才作为谱面解析；之前可写入标题、来源等文字。 |
| **小节 / 段落** | `[...]` 等非音符内容不会产生按键。 |

---

## 设置面板与 setting.ini

设置面板包含「运行与更新」：日志级别、自动更新、全局模式、非管理员模式、启动音效，以及「关闭主窗口时」的关闭行为（最小化到托盘 / 直接退出程序）。保存后立即生效并重新解析谱面。启动音效开启时，启动只播放一个短促的单音提示音（约 0.45 秒后自动松开），不会播放整首乐谱。

`setting.ini` 相关字段：

| 段 | 键 | 说明 |
| :---: | :--- | :--- |
| `[update]` | `nonAdminMode` | 非管理员模式（仅编辑与试听） |
| `[update]` | `startupMusic` | 启动音效：启动时播放一次单音提示音 |
| `[update]` | `inst` | 试听音色（0–127） |
| `[update]` | `log` | 日志级别（0–3） |
| `[update]` | `autoupdate` | 自动更新（默认使用 GitHub Releases） |
| `[update]` | `feed` | 可选：自定义更新源地址（分号分隔），填写后优先于 GitHub Releases |
| `[update]` | `proxy` | 可选：GitHub 下载代理前缀（分号分隔），留空使用内置代理列表 |
| `[setup]` | `globalMode` | 全局模式 |
| `[setup]` | `closeToTray` | 关闭主窗口时的行为：`1` 最小化到托盘（默认），`0` 直接退出程序 |

---

## 命令行与自动化

```powershell
# 生成 version.txt
target\release\IDV-Auto-Performer.exe --out=version

# 解析谱面并导出 JSON（固定使用第五人格 36 键布局）
target\release\IDV-Auto-Performer.exe --dump 谱面.txt dump.json
```

`--dump` 输出的 JSON 字段：

```json
{
  "beats": 12.5,
  "note_count": 20,
  "fit_count": 20,
  "status": "12.5 拍 · 20/20 音符 · 100% 适配游戏",
  "notes": [[delay_ms, time_ms, "z"], [delay_ms, time_ms, null]],
  "midi": { "0": [["Instrument", 0]] }
}
```

---

## 项目结构

<details>
<summary>展开查看完整目录</summary>

```text
项目根目录/
├─ Cargo.toml                 # 包名 idv-performance-assistant，可执行文件 IDV-Auto-Performer.exe
├─ build.rs                   # 写入 Windows PE 产品信息（名称、版本、版权等）
├─ LICENSE                    # MIT 许可（保留上游版权声明）
├─ assets/
│  ├─ builtin_sheets/         # 4 份自带公有领域谱面 + 说明
│  ├─ data/midi_data.ahk      # 音高表与 GM 乐器表
│  ├─ fonts/                  # 内嵌界面字体「华康POP1体W5-简体」
│  ├─ icon.ico / icon.png     # 程序图标与界面图标
│  ├─ example_sheets/ free_sheets/  # 差分测试用谱面
│  └─ changes.md              # 更新日志（启动时展示）
├─ src/
│  ├─ main.rs                 # 程序入口；--out=version / --dump 自动化入口
│  ├─ app.rs                  # 界面、设置、托盘、文件与播放调度
│  ├─ player.rs               # 第五人格自动演奏器与目标窗口检测（dwrg.exe）
│  ├─ sheet.rs                # 简谱解析器与 36 键映射
│  ├─ library.rs              # 乐谱文件夹扫描、缓存、导入
│  ├─ settings.rs             # setting.ini 读写
│  ├─ meta.rs                 # 软件名称、版本、文件名
│  ├─ encrypt.rs              # .dms 加密 / 解密
│  ├─ midi.rs                 # MIDI 试听输出与启动音效
│  ├─ hotkeys.rs              # F8 / F9 / F10 全局热键
│  ├─ win.rs                  # Win32 绑定（窗口、SendInput、WinHTTP、MIDI 等）
│  ├─ update.rs               # 自动更新检查、代理回退下载与自替换
│  └─ logging.rs              # 文件日志
└─ tools/
   ├─ reference_parser.py     # 独立参考解析器（36 键）
   ├─ difftest.py             # Rust --dump 与参考解析器的差分测试
   ├─ verify_builtin_sheets.py# 自带谱面与原始 MIDI 的端到端校验
   ├─ midi_to_jianpu.py       # MIDI -> 简谱转换
   ├─ midi_sources/           # 自带谱面对应的原始 MIDI
   └─ package_release.ps1     # 生成 GitHub Release 附件（zip + sha256 + version.txt）
```

</details>

运行时会在程序目录生成 `setting.ini`、`idv_assistant.log` 和 `乐谱/` 文件夹，它们都已被 `.gitignore` 排除。

---

## 构建与测试

需要 Rust（1.80+，MSVC 工具链）与 Python 3（仅工具脚本需要）。

```powershell
cargo test
cargo build --release
python tools/verify_builtin_sheets.py target/release/IDV-Auto-Performer.exe
python tools/difftest.py --exe target/release/IDV-Auto-Performer.exe --fuzz 300
```

| 命令 | 说明 |
| --- | --- |
| `cargo test` | 解析器、36 键映射、播放器按键码、加密（含 UTF-16LE `.dms` 读取与回环）、更新（GitHub Release 解析、代理线路顺序）、目录扫描等 53 项单元测试 |
| `verify_builtin_sheets.py` | 用原始 MIDI 重新计算事件，与 `--dump` 输出逐项比对（事件数、延迟、时值、按键、适配数） |
| `difftest.py` | 对内置谱面与随机谱面做 Rust / Python 参考解析器差分测试 |

---

## 发布新版本

自动更新读取 `releases/latest` 的 `tag_name` 和更新包附件的 SHA-256 digest，因此每个版本需要发布一个 Release：

```powershell
cargo build --release
powershell -ExecutionPolicy Bypass -File tools/package_release.ps1
```

脚本会在 `dist/` 生成三个文件，上传到对应 Release 即可：

| 文件 | 用途 |
| --- | --- |
| `IdentityVAutoPerformer.zip` | 更新包，zip 根目录下是 `IDV-Auto-Performer.exe` |
| `IdentityVAutoPerformer.zip.sha256` | 更新包 SHA-256（同时用于自定义 `feed` 更新源） |
| `version.txt` | 当前版本号（自定义 `feed` 更新源使用） |

Release 的 tag 使用 `v1.0.0` 形式（带不带 `v` 前缀都能识别）。发布前用户本地的 `setting.ini` 中 `[update] last` 记录当天已检查过，因此新版本通常在次日首次启动时被检测到。

---

## 更新日志

### v1.0.0

首个公开版本（IDV Auto Performer / 第五人格演奏助手）。

- **演奏**：完整《第五人格》36 键布局（21 白键 + 15 黑键，MIDI 48–83 全半音直接映射）；支持长按、和弦 `(...)`、连音 `{...}`、琶音 `~`、回退 `rollback=`；`F9` 开始/停止、`F10` 暂停/继续，非全局模式下失焦立即松开全部按键。
- **谱面**：左右分栏界面（左侧乐谱文件夹、右侧概览与谱面编辑）；递归扫描 `乐谱/`，支持导入、搜索、置顶收藏、`.txt` 简谱与 `.dms` 加密谱面（UTF-16LE 兼容原版 DoMiSo）。
- **试听与音效**：内置 MIDI 输出试听；启动音效开关开启时启动只播放一个短促单音。
- **设置面板**：日志级别、自动更新、全局模式、非管理员模式、启动音效、关闭主窗口行为（最小化到托盘 / 直接退出程序），全部选项统一为圆角行卡片样式。
- **窗口与托盘**：自定义圆角标题栏与柔和投影，可自由拖拽缩放；置顶按钮默认关闭、点击切换；托盘菜单随主窗口状态动态切换显示/隐藏，提供试听、打开乐谱文件夹、GitHub 主页、更新历史，带单实例保护。
- **外观**：界面文字统一使用内嵌「华康POP1体W5-简体」；顶部状态指示显示「第五人格 · 游戏正在运行 / 游戏未打开」。
- **自动更新**：每日从 GitHub Releases 检查新版本；下载按「GitHub 直连 → 国内代理线路」依次回退，并校验 SHA-256。

更早的开发记录见 [`assets/changes.md`](assets/changes.md)。

---

## 许可与致谢

本项目基于上游 AutoHotkey 项目的解析与演奏逻辑重写而来，遵循 MIT 许可，详见 [`LICENSE`](LICENSE)。原始版权与许可声明予以保留。