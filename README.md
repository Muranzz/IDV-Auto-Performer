# DoMiSo-Universal · Rust 重构版

这是对 GitHub 开源项目 [Nigh/DoMiSo-Universal](https://github.com/Nigh/DoMiSo-Universal)（自动弹琴人偶 / Domiso Genshin，原版为 AutoHotkey v1 桌面程序）的 Rust 重写。功能对齐原版 `0.99.9`：从简谱（数字谱）解析出 MIDI 时间线用于试听，并通过模拟按键在《原神》/《第五人格》里自动演奏；同时保留原版的窗口布局、托盘菜单、设置面板、热键、`.dms` 加密谱面与自动更新机制。界面在原版 500×782 布局基础上重做为现代浅色卡片风格，按钮、选项、提示、托盘、对话框等全部可见文案均已中文化。在移植基础上新增：主界面「设置」按钮、F10 暂停 / 继续、设置中的「原神模式 / 第五人格模式」切换、第五人格开启 15 个黑键后的完整 36 键布局、21 白键下可选的黑键处理模式，以及主界面可直接选择的 4 份内置公有领域乐谱。

![主界面截图](docs/screenshot.png)

## 界面与中文化

- **整体风格**：上下柔和渐变背景（浅粉 → 浅蓝灰），编辑区、设置面板、对话框均为带阴影的圆角白色卡片；标题栏改为自绘（左侧桃红竖条 + 26px 加粗标题「自动弹琴人偶」+ 副标题「原神 / 第五人格」，右侧依次为带齿轮图标的「设置」胶囊按钮、自绘最小化 / 关闭圆形按钮，点击「设置」直接打开设置面板）。
- **按钮**：播放（桃红实心、播放图标）/ 停止（浅粉描边、停止图标）、试听（青绿实心、喇叭图标）/ 停止、退出、打开文件、加密发布（绿色实心、锁图标）——全部为自绘圆角按钮 + 矢量图标，并带悬浮/按下/禁用状态。
- **自带乐谱**：编辑区顶部新增「自带乐谱」下拉框，内置 4 份随 exe 打包的公有领域钢琴谱（致爱丽丝主题节选、G大调小步舞曲、欢乐颂、C大调前奏曲 BWV 846），选中即载入并重新解析；编辑文本或打开外部文件后下拉框恢复为「选择自带乐谱…」。
- **信息行与状态栏**：左侧胶囊依次为 `F8 停止` / `F9 开始` / `F10 暂停`；`F10` 胶囊在自动演奏时可点击，暂停后变为琥珀色的 `F10 继续`。右侧乐器下拉框以 `编号 · 中文乐器名` 显示（如 `012 · 颤音琴`，数据来自 `midi_data.ahk` 的中文名）；底部状态栏显示「29 拍 · 16/19 音符 · 84.21% 适配游戏」及状态圆点「待机 / 演奏中 / 已暂停 / 试听中」。
- **文字中文化**：全部按钮、下拉选项、托盘菜单（版本 v… / 设置… / GitHub 主页 / 捐助作者 / 更新历史 / 退出）、设置面板（游戏模式、15 键黑键、黑键模式、日志级别、自动更新、全局模式、非管理员模式、启动音乐及说明）、消息/更新对话框（提示 / 发现新版本 / 更新完成 / 更新失败，按钮 确定 / 暂不 / 立即下载 / 立即重启）、文件选择框标题与过滤器、所有错误提示、以及 `domiso.log` 里的运行日志均为中文。
- **字体**：中文正文使用微软雅黑（`msyh.ttc`，回退黑体/宋体），标题与加粗文字使用微软雅黑粗体（`msyhbd.ttc`）+ Segoe UI Semibold，编辑区使用 Consolas。

| 设置面板（游戏模式 / 15 键黑键 / 黑键模式） | 消息对话框 |
| --- | --- |
| ![设置面板](docs/screenshot-setup.png) | ![消息对话框](docs/screenshot-dialog.png) |

暂停状态（`F10 继续` 胶囊高亮，状态栏显示「已暂停」）：

![暂停状态](docs/screenshot-paused.png)

## 新增功能说明

### F10 暂停 / 继续

- 全局热键 **F10**（后台线程轮询 `GetAsyncKeyState`，与 F8 / F9 同一机制）可在自动演奏过程中随时暂停或继续；演奏期间主界面的 `F10 暂停` 胶囊同样可点击。
- 暂停时会冻结时间线并松开所有仍按住的琴键；继续时从暂停点接着播放，并重新按下暂停瞬间尚未结束的长按音符（剩余时长不变），不会重新热身 500ms。
- 按下 F8 停止会清除暂停状态；未在演奏时按 F10 不产生任何效果；`domiso.log` 会记录「已暂停自动演奏 / 继续自动演奏」。

### 游戏模式与原神 / 第五人格键位

设置面板顶部新增「游戏模式」下拉（写入 `setting.ini` 的 `[setup] gameMode=`，0 = 原神模式，1 = 第五人格模式，保存后立即重解析并生效）：

| 模式 | 目标窗口 | 黑键行为 | 白键映射 |
| --- | --- | --- | --- |
| 原神模式（默认） | 仅查找 `GenshinImpact.exe` / `YuanShen.exe` | 不支持黑键：黑键始终按下方「黑键模式」处理（忽略 / 降低 / 升高 / 智能） | 原版 21 白键：`z x c v b n m` / `a s d f g h j` / `q w e r t y u` |
| 第五人格模式 | 仅查找 `dwrg.exe` | 可在设置中「开启 15 键黑键」；关闭时沿用「黑键模式」处理 | 关闭黑键时同原版 21 白键；开启黑键后切换为 36 键布局（见下） |

**第五人格开启 15 键黑键后的完整 36 键布局**（设置 → 第五人格模式 → 开启 15 键黑键，`setting.ini` 的 `[setup] idvBlackKeys=1`）：

| 音区 | 白键（1 2 3 4 5 6 7） | 黑键（#1 #2 #4 #5 #6） |
| --- | --- | --- |
| 高音（MIDI 72–83） | `Q W E R T Y U` | `2 3 5 6 7` |
| 中音（MIDI 60–71） | `Z X C V B N M` | `S D G H J` |
| 低音（MIDI 48–59） | `,` `.` `/` `I` `O` `P` `]` | `L` `;` `9` `0` `-` |

注意低音 5 是英文字母 `I`（不是数字 1）；黑键与白键使用同一 MIDI 基准（C3=48 … C4=60 … B5=83），`#`/`b` 都会直接映射到对应黑键（如 `1#`/`2b` → 中音 `S`）。开启黑键时设置里的「黑键模式」下拉会置灰并提示「已开启 15 键黑键，黑键直接映射」；原神模式下「开启 15 键黑键」开关置灰不可用（`idvBlackKeys` 的值会被保留但不生效）。

- 目标窗口检测按模式过滤：原神模式提示「未检测到《原神》正在运行！请先打开游戏。」，第五人格模式提示「未检测到《第五人格》正在运行！请先打开游戏。」；「全局模式」仍以当前前台窗口为目标，键位按所选游戏模式决定。
- 播放按键除字母外还支持第五人格黑键布局用到的数字 `0`–`9` 与标点 `,` `.` `/` `;` `]` `-`（映射到 Windows `VK_OEM_*` 虚拟键）；暂停/停止时统一释放三种布局中出现过的全部按键。
- 日志会记录「已找到游戏窗口：第五人格（dwrg.exe）」以及保存时的「设置已保存：游戏模式=第五人格模式，15 键黑键=开启，黑键模式=0」。

### 黑键模式（设置 → 黑键模式）

当黑键没有直接映射时（原神模式始终如此；第五人格模式关闭 15 键黑键时），黑键 `#` / `b` 可在设置面板的「黑键模式」下拉中处理（写入 `setting.ini` 的 `[setup] blackKeyMode=`，保存后立即重新解析并刷新状态栏适配率）：

| 选项 | 值 | 行为 |
| --- | --- | --- |
| 0 · 忽略黑键 | 0（默认） | 与原版一致，黑键不发声 |
| 1 · 降低半音 | 1 | 黑键用下方白键代替（C# → C，Eb → D） |
| 2 · 升高半音 | 2 | 黑键用上方白键代替（C# → D，Eb → E） |
| 3 · 智能升降 | 3 | `#` 升号用上方白键、`b` 降号用下方白键（1# → 2，3b → 2） |

映射同时作用于单音、和弦 `(...)` 与连音 `{...}`，并计入「适配游戏」百分比；超出 21 键音域的音符仍会被跳过。`--dump` 不带额外参数时始终按原神模式 +「忽略黑键」运行，保证与参考解析器的差分基线不变。

### 自带乐谱（主界面 → 自带乐谱）

`assets/builtin_sheets/` 下有 4 份公有领域钢琴谱（来源均为 Mutopia Project，原始 MIDI 存于 `tools/midi_sources/`），由 `tools/midi_to_jianpu.py` 自动转换为本项目简谱语法，并通过 `include_str!` 内嵌进 exe：

| 内置选项 | 文件 | 音符数 | 音域（MIDI） | 调 / 速度 | 原神忽略黑键 | 原神智能升降 | 第五人格 15 键黑键 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 致爱丽丝（主题节选） | `fur_elise_theme.txt` | 67 | 48–76 | 1=C · 72 BPM | 58/67（86.57%） | 100% | 100% |
| G大调小步舞曲 | `minuet_g.txt` | 204 | 50–83 | 1=G · 140 BPM | 180/204（88.24%） | 100% | 100% |
| 欢乐颂 | `ode_to_joy.txt` | 238 | 48–74 | 1=G · 100 BPM | 213/237（89.87%） | 100% | 100% |
| C大调前奏曲（BWV 846） | `prelude_c.txt` | 549 | 48–81 | 1=C · 60 BPM | 510/548（93.07%） | 100% | 100% |

- 转换规则与音高基准详见 `assets/builtin_sheets/README.md`：MIDI 60 为中央 `1`（C4），与 21 白键 / 36 键映射使用同一基准；双手同时落键写成和弦 `( ... )`；超出 C3–B5（MIDI 48–83）的低音/高音按八度折叠进音域，不丢音；休止用越界音 `-------1<时值>` 编码（解析器仅保留时值、不发声）。
- 转换器 `tools/midi_to_jianpu.py` 支持 `--track upper|both|all`、`--start-beat/--end-beat`、`--transpose`、`--key`、`--bpm`、`--mode block|melody`、`--no-fold`；`tools/verify_builtin_sheets.py` 会用 release 版 `--dump` 在「原神忽略黑键 / 原神智能升降 / 第五人格 15 键黑键」三种布局下把解析结果与原始 MIDI 事件逐一比对（延迟、时值、按键、适配计数），4 份谱面 × 3 种布局全部通过。

## 功能对照

| 原版（AHK v1） | Rust 版 | 说明 |
| --- | --- | --- |
| `DoMiSo.ahk` 解析器（bpm / 调号 `1=` / `rollback=` / 八度 / 升降 / 时值 `/ - .` / 和弦 `()` / 连音 `{}` / 琶音 `~`） | `src/sheet.rs` | 逐行逐 token 等价移植，含原版怪癖（见下）；另加 `KeyLayout`（游戏模式 / 第五人格 15 键黑键 / 黑键模式） |
| `lib/Music.ahk` `NotePlayer`（winmm MIDI 输出） | `src/midi.rs` | `midiOutOpen/ShortMsg/SetVolume/Reset/Close`，独立线程按时间线回放 |
| `DoMiSo.ahk` 自动演奏状态机（21 键映射、长按/点按、窗口切换、global 模式） | `src/genshin.rs` | `SendInput` 按键；按所选游戏模式查 `GenshinImpact.exe` / `YuanShen.exe` 或 `dwrg.exe`；21 白键 + 第五人格 36 键（字母/数字/`VK_OEM_*`）；新增暂停/继续状态 |
| `Gui.ahk` GDI+ 自绘界面（500×782、斜线底纹、配色、按钮状态、拖动标题） | `src/app.rs`（eframe/egui） | 沿用 500×782 布局与全部交互，重做为浅色卡片式 UI + 全中文，新增标题栏「设置」按钮、F10 胶囊与「自带乐谱」下拉 |
| `menu.ahk` 托盘菜单（版本 / Setup / Github / Donate / History / Exit） | `src/app.rs`（tray-icon） | 中文托盘菜单：版本 / 设置… / GitHub 主页 / 捐助作者 / 更新历史 / 退出；左键托盘显示主窗；更新历史打开 `assets/changes.md` |
| `setup_gui.ahk` 设置面板（日志级别、自动更新、Global Mode、非管理员、启动音乐） | `src/app.rs` `src/settings.rs` | 自绘遮罩 + 卡片式设置面板：游戏模式、15 键黑键开关、黑键模式、日志级别下拉与 5 个开关；保存写 `setting.ini`，即时生效 |
| `Encrypt.ahk` `.dms` 加解密与发布标记 | `src/encrypt.rs` | 8 字节魔数 + 明文/密文段，XOR 密钥流与 AHK 版互通 |
| `update.ahk` + `updater.c` 自动更新 | `src/update.rs`（WinHTTP + zip） | 每日检查、镜像回退、下载 `DomisoGenshin.zip`、临时副本自替换更新；界面提示与日志均为中文 |
| `log.ahk` 日志轮转 | `src/logging.rs` | `domiso.log`，超 512KB 删、超 128KB 截半 |
| `UAC()` 管理员自提升 | `src/win.rs` `src/main.rs` | 非管理员且无 `/restart` 参数时 `ShellExecuteW "runas"` 重启自身 |
| `data/midi_data.ahk` | `assets/data/midi_data.ahk`（内嵌） | 128 乐器名 + 音名表，运行时按原版正则语义查找 |
| 全局热键 F8 停止 / F9 开始 | `src/hotkeys.rs` | 后台线程轮询 `GetAsyncKeyState`（8ms）；新增 F10 暂停 / 继续 |

Win32 API 全部在 `src/win.rs` 中直接 `extern "system"` 声明，不依赖 `windows-sys` 等绑定库；第三方 crate 仅 `eframe/egui`、`tray-icon`、`rfd`（文件对话框）、`zip`、`image`。

## 构建与运行

要求：Rust 1.80+（开发时使用 1.100.1，MSVC 工具链），Windows 10/11。

```powershell
cd domiso-rs
cargo build --release
# 产物: target\release\Domiso-Genshin.exe（约 4.4 MB）
```

- 双击运行默认会弹出 UAC 请求管理员权限（自动演奏需要向游戏窗口发送按键）。调试时可用 `Domiso-Genshin.exe /restart` 跳过提权。
- 运行目录为 exe 所在目录：会在此生成 `setting.ini`、`domiso.log`，加密谱面 `.dms` 也写在这里。
- 默认会自动检查更新；离线或不想联网可在托盘 → 设置… 里关闭「自动更新」，或直接忽略（失败只写日志）。

### 命令行 / 验证模式

可执行文件是 GUI 子系统（无控制台），提供两个便于脚本和测试的参数：

```powershell
# 写 version.txt（与原版 --out=version 一致）
Domiso-Genshin.exe --out=version

# 把谱面解析结果导出为 JSON（支持 .dms 自动解密、含 ====== 的分享文本自动取后半段）
Domiso-Genshin.exe --dump "谱面.txt" "out.json"
# 可选：指定键位布局做离线校验（不带参数时与原版基线一致）
Domiso-Genshin.exe --dump "谱面.txt" "out.json" --mode=idv --idv-blackkeys
Domiso-Genshin.exe --dump "谱面.txt" "out.json" --mode=genshin --blackmode=3
```

`--dump` 输出的 JSON 含 `beats`、`note_count`、`genshin_fit_count`、`status`、`genshin`（自动演奏事件数组）和完整 MIDI 时间线，用于离线回归验证。可选参数：`--mode=genshin|idv`、`--idv-blackkeys`、`--blackmode=0..3`；三者缺省为原神模式 + 忽略黑键。

## 测试与验证

```powershell
cargo test                 # 34 个单元测试
python tools\difftest.py --fuzz 150
python tools\verify_builtin_sheets.py target\release\Domiso-Genshin.exe
```

- **单元测试**：解析器各语法、`.dms` 往返、热键映射（含 F10）、版本比较、时间线生成、AHK 数值舍入、黑键模式（单音 / 和弦 / 连音 / 智能升降 / ini 编码往返）、游戏模式编码与 ini 解析、第五人格 36 键完整映射（低/中/高音白键 + 15 黑键、`#`/`b`）、原神模式忽略 15 键黑键开关、目标游戏按模式过滤、第五人格标点/数字虚拟键码与暂停状态开关等，共 34 项。
- **差分测试**：`tools/reference_parser.py` 是按 `DoMiSo.ahk` 原逻辑独立编写的 Python 参考解析器（不是从 Rust 翻译的），`tools/difftest.py` 调用 `Domiso-Genshin.exe --dump` 对逐条结果做严格比较。本轮改动后重跑仓库自带 14 份谱面（`example_sheets/`、`free_sheets/`）+ 150 份随机谱面共 164 例，逐字段一致、0 失败；此前全量 503 例（含 489 份随机谱）亦全部一致；另有 11 份随机谱因触发原版 `NotePlayer.Delay` 的负偏移异常而被跳过（原版会直接抛异常中断解析，Rust 版宽容处理，见“已知差异”）。
- **内置乐谱校验**：`tools/verify_builtin_sheets.py` 对 4 份自带谱面分别用 release 版 `--dump` 在原神忽略黑键 / 原神智能升降 / 第五人格 15 键黑键三种布局下运行，事件数、每个音的延迟（±1ms）、时值、按键字符与 `适配游戏` 计数均与原始 MIDI 重算结果一致（12/12 组通过）。
- **界面实测**：release 版以 `/restart` 方式在本机实际启动并截图（`docs/screenshot.png`）：
  - 主界面「自带乐谱」下拉列出 4 份中文谱名；选择「致爱丽丝（主题节选）」后编辑区显示转换后的简谱，在第五人格模式开启 15 键黑键时状态栏显示「24 拍 · 67/67 音符 · 100% 适配游戏」，原神模式忽略黑键时为「24 拍 · 58/67 音符 · 86.57% 适配游戏」。
  - 点击标题栏「设置」按钮打开设置面板：游戏模式下拉含「原神模式 / 第五人格模式」两项；原神模式下「开启 15 键黑键」置灰且说明为「仅第五人格模式可用」；切到第五人格模式后开关可用，开启后「黑键模式」下拉置灰并提示「已开启 15 键黑键，黑键直接映射」（`docs/screenshot-setup.png`）；保存后 `setting.ini` 写入 `gameMode=1`、`idvBlackKeys=1`，重启后仍生效；切回原神模式保存后 `gameMode=0`，黑键仍按「黑键模式」处理（选择「3 · 智能升降」时状态栏为「29 拍 · 17/19 音符 · 89.47% 适配游戏」，恢复「0 · 忽略黑键」后为「29 拍 · 16/19 音符 · 84.21% 适配游戏」）。
  - 原神模式下未运行游戏时点击「播放」弹出「未检测到《原神》正在运行！请先打开游戏。」，点击「确定」正常关闭（`docs/screenshot-dialog.png`）。
  - 用一个自编译的、进程名为 `dwrg.exe` 的模拟可见窗口验证第五人格识别：点击「播放」后日志记录「已找到游戏窗口：第五人格（dwrg.exe）」，界面进入「演奏中」；按 F10 后胶囊变为 `F10 继续`、状态栏琥珀色「已暂停」、日志记录「已暂停自动演奏」；再按 F10 恢复「演奏中」、日志记录「继续自动演奏」（窗口激活时点击胶囊同样可切换）；按 F8 停止回到「待机」（`docs/screenshot-paused.png`）。

### 尚未实机验证的部分

本次只做了静态验证、界面启动/点击验证与模拟窗口验证，以下涉及真实设备/游戏/系统交互的路径仅保证编译通过、逻辑对照原版，未在真机上跑通：

- 在真实《原神》/《第五人格》客户端中的自动演奏、第五人格开启 15 键黑键后的实际按键布局/标点键（`,` `.` `/` `;` `]` `-` 与数字 `2 3 5 6 7 9 0`）在游戏内是否全部生效（本机未安装游戏，仅完成映射逻辑、解析校验与界面/模拟 `dwrg.exe` 窗口验证）
- MIDI 试听（「试听」按钮，依赖本机 MIDI 输出设备）
- 托盘图标交互、全局热键 F8/F9/F10 在真实游戏前台下后台响应的表现
- UAC 提权重启流程（测试时用 `/restart` 跳过）
- 自动更新下载与自替换更新器（更新源仍是原版 AHK 仓库；当前版本为 1.0.0，不会触发原版更新）

## 目录结构

```
domiso-rs/
├─ Cargo.toml
├─ src/
│  ├─ main.rs       入口：CLI 模式、UAC、cwd、日志、启动 GUI
│  ├─ meta.rs       版本号、仓库/捐赠链接、更新文件名与镜像列表
│  ├─ settings.rs   setting.ini 读写
│  ├─ logging.rs    domiso.log 轮转日志
│  ├─ sheet.rs      简谱解析器、MIDI 时间线、音名表/乐器表
│  ├─ encrypt.rs    .dms 加解密、发布标记
│  ├─ midi.rs       NotePlayer（winmm MIDI 回放线程）
│  ├─ genshin.rs    自动演奏状态机（原神 / 第五人格窗口查找 + SendInput + 暂停/继续）
│  ├─ hotkeys.rs    F8/F9/F10 轮询
│  ├─ win.rs        Win32 FFI 声明与封装（含 WinHTTP）
│  ├─ update.rs     检查更新 / 下载 / 自替换 helper
│  └─ app.rs        egui 界面、托盘、设置面板、对话框
├─ assets/          图标、changes.md、midi_data.ahk、示例谱与曲库
│  └─ builtin_sheets/  4 份内置公有领域简谱 + README（来源/许可/转换规则）
├─ tools/           reference_parser.py、difftest.py、midi_to_jianpu.py（MIDI→简谱转换）、
│                   verify_builtin_sheets.py（内置谱面端到端校验）、midi_sources/（原始 MIDI）
└─ docs/            screenshot.png（主界面）、screenshot-setup.png（设置面板）、screenshot-dialog.png（提示框）、screenshot-paused.png（暂停状态）
```

## 原版语义保留说明

以下均为原版实际行为（部分看似 bug），Rust 版刻意保持一致并由测试固定：

- 默认 `bpm=80`（一拍 750ms）、默认 `1=C`（60）；`bpm=` 仅在 `30 < v < 600` 时生效。
- `1=<key>` 的查找是**区分大小写**的：原版正则以 `i` 选项捕获原文后，在 NoteData 中做无 `i` 的 `(\d\d?\d?)\s<key>\s` 匹配，因此 `1=c`、`1=B`（NoteData 最后一行 `71 B` 后没有空白）、`1=bb`（只捕获到 `b`/`B`）都不会改变基调；`1=F#`、`1=F5#` 正常。
- `rollback=` 的值乘当前拍长；不超过当前位置时回退并同步 `genshin_delay`，否则 MIDI 与 `genshin_delay` 归零。
- 数字 `0` 不是休止符：沿用 `baseOffset[0] == 0`，`0` 发出的是基调音（默认 `60` → 按键 `a`）。
- 和弦 `(...)`、连音 `{...}` 不跨行（每行重置状态），未闭合的缓存直接丢弃。
- 和弦时长取缓存内最大时值，`)/--` 等尾巴再经 `extra_length_parser`；连音 `}` 后标记决定整组总时长并按原时值比例分配。
- 琶音 `~` 每多一个音把时间线向前回退 `last_noteTime`、加 40ms 并累计扣除，且不计入 `total_beats`；若当前音时值 `<= arpeggio_delay+20` 则忽略该音。
- 取整全部使用 AHK `Round()` 的银行家舍入（`round_ties_even`）。
- 21 键映射：`48 z, 50 x, 52 c, 53 v, 55 b, 57 n, 59 m, 60 a, 62 s, 64 d, 65 f, 67 g, 69 h, 71 j, 72 q, 74 w, 76 e, 77 r, 79 t, 81 y, 83 u`。
- 自动演奏：开始 500ms 预热；长按（`time >= 80ms`）保持按下并在 `delta >= delay+time-80` 且目标窗口前台时释放，短按为按下+抬起；切换音符前 40ms 预释放同键；非 global 模式窗口失去前台立即停止；停止时对所有映射键发 key-up。
- `.dms`：8 字节头 `80 FE "domiso"` + 4 随机字节 + `u16LE` 明文长/密文长；加密密钥初值 `AA 55 DE AD` 循环异或明文，再与随机 4 字节异或，密文按 4 字节循环异或；发布标记为 6 个等号 `======`。

## 与原版的已知差异

- **新增 F10 暂停 / 继续**：原版没有暂停功能；暂停时冻结时间线并松开仍按住的键，继续时重新按下尚未结束的长按音符后从暂停点继续。
- **新增游戏模式（原神模式 / 第五人格模式）**：`setting.ini` 的 `[setup] gameMode=0/1`。原神模式只匹配原神进程、不支持 15 键黑键；第五人格模式只匹配 `dwrg.exe`，并可选择开启 15 键黑键（`[setup] idvBlackKeys=1`）。
- **新增第五人格 36 键布局**：开启后 21 白键改用第五人格黑键界面的键位（低音 `,` `.` `/` `I` `O` `P` `]`，中音 `Z`-`M`，高音 `Q`-`U`），15 个黑键直接映射（低音 `L` `;` `9` `0` `-`，中音 `S` `D` `G` `H` `J`，高音 `2` `3` `5` `6` `7`）；关闭时沿用 21 白键 + 黑键模式。
- **新增黑键模式设置**：默认「0 · 忽略黑键」与原版行为一致；可选「降低半音 / 升高半音 / 智能升降」，写入 `setting.ini` 的 `[setup] blackKeyMode`，仅在未开启第五人格 15 键黑键时生效。`--dump` 不读取 `setting.ini`，缺省始终按原神模式 + 忽略黑键输出，保持差分测试基线。
- **新增主界面自带乐谱选择**：4 份公有领域钢琴谱内嵌进 exe，可从「自带乐谱」下拉直接载入；`--dump` 追加可选参数 `--mode=`、`--idv-blackkeys`、`--blackmode=` 便于离线校验不同键位布局。
- **标题栏新增「设置」按钮**：原版只能从托盘菜单打开设置；Rust 版主界面标题栏也可直接打开。
- **编辑器改动即时解析**：原版只在点击按钮/加载文件时解析；Rust 版文本变化后即刷新解析结果与状态栏，避免试听/演奏时数据过期。
- **设置即时生效**：原版保存设置后重载进程；Rust 版直接应用到当前实例（「非管理员模式」仍会提示需重启）。
- **热键实现**：用轮询 `GetAsyncKeyState` 取代 AHK 的键盘钩子；在游戏独占全屏/高权限窗口下若失效，请改用按钮或窗口化模式。
- **自动更新器**：原版调用独立 `updater.exe`；Rust 版把自己复制到 `%TEMP%\domiso_updater_<pid>.exe` 以 `___ORIGIN_ME___` 参数运行同一份程序的 helper 分支完成解压覆盖与重启。
- **负偏移**：原版 `NotePlayer.Delay` 遇到 `Offset+Length < 0` 会抛未捕获异常中断整个解析；Rust 版直接累加，不中断（一般只在先 `rollback` 到开头又立刻用琶音的极端谱面出现）。
- **示例谱 changelog 换行**：原版 `ReadLine` 拼接 changes.md 时各条目间没有换行，Rust 版补上了 `\n`。
- **自动更新源**：`meta.rs` 中仍沿用上游 `Nigh/DoMiSo-genshin` 的发布地址；当前版本为 1.0.0，不会触发原版更新。如需发布 Rust 版，请改 `meta.rs` 的 `GITHUB_PAGE` / `DOWNLOAD_URL_PATH` / `MIRROR_LIST` 与 `VERSION`。
- 连音 `{}` 中 `note <= 0` 的事件在 `--dump` 中 `note` 为 `null`（原版 AHK 关联数组取不到键得到空字符串，演奏时同样不按键）。

## 致谢与许可

- 原项目 [Nigh/DoMiSo-Universal](https://github.com/Nigh/DoMiSo-Universal)，MIT License，Copyright (c) 2021 Nigh；本仓库的 `LICENSE` 为其原文。
- 原项目中的 `lib/Music.ahk`（`NotePlayer` 时间线设计）源自 Anthony Zhang 的 [ProgressPlatformer](https://github.com/Uberi/ProgressPlatformer)（GNU AGPL v3）；Rust 版的 `midi.rs` / `sheet.rs` 时间线逻辑为其语义重写，如需再分发请留意该部分的许可来源。
- `assets/example_sheets`、`assets/free_sheets`、`assets/data/midi_data.ahk`、`assets/changes.md` 等资源均来自原仓库。
- 内置乐谱（`assets/builtin_sheets/`）的原始 MIDI 来自 [Mutopia Project](https://www.mutopiaproject.org/)（Public Domain 条目：贝多芬《致爱丽丝》WoO 59、巴赫《G 大调小步舞曲》BWV Anh. 114、贝多芬《欢乐颂》、巴赫《C 大调前奏曲》BWV 846），具体来源链接与许可见 `assets/builtin_sheets/README.md`。