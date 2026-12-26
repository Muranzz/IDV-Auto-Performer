# 第五人格演奏助手源码架构

工程保留单个 Cargo 包和可执行文件，桌面与命令行共用领域模型和应用服务。启动与参数分流见 [main.rs](../src/main.rs) 和 [bootstrap.rs](../src/bootstrap.rs)。命令行按调用方工作目录解析路径，在切换目录、提权、托盘和单实例初始化之前执行。

## 1. 分层与依赖

图中箭头从调用方指向它可以依赖的模块。启动代码负责装配。业务计算集中在领域层，Windows 相关代码集中在基础设施层。

```mermaid
flowchart TD
    Boot["main.rs / bootstrap.rs · 启动与装配"] --> UI["app · 桌面交互"]
    Boot --> CLI["cli · 命令行"]
    Boot --> Infra["infra · 文件、网络、Windows"]
    UI --> S["services · 应用流程"]
    CLI --> S
    UI --> D["domain · 乐谱与演奏规则"]
    S --> D
    S --> Infra
    Infra --> D
    UI -->|"仅窗口、托盘和原生对话框桥接"| Infra
```

| 层 | 负责什么 | 边界 |
| --- | --- | --- |
| 交互层 `app/`、`cli/` | 界面绘制、表单草稿、命令行参数和报告呈现 | 两个入口独立。页面返回操作意图，避免在绘制函数中直接保存文件、启动播放线程或发起网络请求 |
| 应用层 `services/` | 打开和保存文档、导入导出、播放协调、曲库任务、更新流程 | 输入为路径、选项和业务数据，返回结果或事件。这里不持有 `egui::Context`、控件和窗口句柄 |
| 领域层 `domain/` | 谱面模型、文本与字节转换、时间线、跟谱排版、练习规则 | 输入相同即可复现输出。运行时文件访问、设备、系统时间和界面依赖留在外层 |
| 基础设施层 `infra/` | 文件读写、INI、日志、Win32、WinMM、网络和进程 | 接受明确参数，返回数据或错误。这里不打开应用内弹窗，也不访问 `AssistantApp` |

服务可以直接调用具体的基础设施函数。需要模拟设备、替换网络请求或隔离平台时，再为对应操作引入小接口。模块入口显式导出必要类型，跨模块导入写明来源，逐批替换 `use super::*`。应用层和领域层不通过 `crate::app` 获取共享类型。

**依赖检查**　`domain` 不引用 `app`、`cli`、`services`、`infra`、`egui` 或 Win32。`infra` 不引用 `services`，例如 INI 层读写键值，设置服务把键值映射为 `Settings`。服务把播放选项和时间线传给对应的工作线程，设备层只负责执行设备操作。初期用代码评审核对这些方向。

## 2. 源码目录

模块入口使用同名文件和目录，例如 `app.rs` 配合 `app/`。以下路径均以 `src/` 为起点。

```text
src/
├── main.rs                   参数分流、进程退出码
├── bootstrap.rs              桌面启动、工作目录、权限、单实例、资源清理
├── meta.rs                   应用名称、版本、仓库与发布文件名
├── cli/                      dump、import_midi、report、路径检查
├── app.rs                    eframe 入口、每帧调度
├── app/
│   ├── shell/                窗口、托盘、热键和后台消息接收
│   ├── stage/                主布局、标题栏、曲库、曲目概览、状态栏
│   ├── score/                编辑器、跟谱、卡片定位、五线谱、简谱
│   ├── transport/            进度条、倍速、区间循环、36 键预览
│   ├── settings/             导航、各设置页、关于、协议、主题预览
│   ├── dialogs/              MIDI 导入、DMS 导出、曲目信息、通用提示
│   └── design/               调色板、字体、图标、按钮与基础绘制
├── services/
│   ├── document.rs           当前文档、解析刷新、保存与切换
│   ├── library.rs            扫描调度、缓存、最近打开、置顶与筛选
│   ├── transfer/             MIDI 导入、乐谱导入、DMS 导出
│   ├── playback/             播放协调、自动演奏和试听工作线程
│   ├── preferences.rs 与 preferences/  设置模型、校验、目录记忆与保存策略
│   └── update/               检查、下载、校验、安装流程
├── domain/
│   ├── score/                记谱模型、解析器、音符、时间线、音色表
│   ├── notation/             跟谱事件、分小节、排版与播放位置映射
│   ├── document/             TXT/DMS 格式、曲目信息、正文提取与序列化
│   ├── midi_import/          MIDI 解码、选轨、量化、移调、生成简谱
│   └── playback/             时钟、范围、播放选项、按键提示与索引
└── infra/
    ├── storage/              曲库遍历、文件写入、INI、导出副本
    ├── windows/              窗口、单实例、系统目录、选择器、按键与 MIDI 设备
    ├── network.rs            WinHTTP、重定向、下载
    ├── installer.rs          更新包解压、等待旧进程、替换与重启
    └── logging.rs            日志落盘与错误收集
```

根目录继续保留 `assets/`、`tools/`、`build.rs`、`Cargo.toml` 和发布目录 `dist/`。源码迁移不改变用户的 `setting.ini`、`乐谱/`、命令行参数及更新包布局。

## 3. 迁移对照

| 旧入口 | 当前位置 | 修改时需要注意 |
| --- | --- | --- |
| `app/stage_ui.rs` | [主布局](../src/app/stage/layout.rs)、[谱面](../src/app/score.rs)、[播放控件](../src/app/transport.rs) | 先收集操作，再按顺序执行。点击跳转与跟谱居中共用卡片坐标 |
| `app/ui_main.rs`、`app/practice_ui.rs` | [进度和琴键几何](../src/app/transport/geometry.rs)、[播放会话](../src/services/playback.rs) | 共享逻辑已迁出，旧视图已移除 |
| `app/actions.rs` | [桌面事件](../src/app/shell/events.rs)、[应用服务](../src/services.rs) | 按钮、热键和托盘共用播放会话 |
| `app/theme.rs`、`app/ui_modals.rs` | [设计组件](../src/app/design.rs)、[设置](../src/app/settings.rs)、[弹窗](../src/app/dialogs.rs) | 主题预览可取消，保存时合并最新配置 |
| `app/midi_ui.rs`、`app/dms_export.rs`、`app/song_ui.rs` | [导入导出服务](../src/services/transfer.rs) 与 `app/dialogs/` | 转换选项、预览和提交分开，写副本时独占创建 |
| `app/file_dialogs.rs` | [界面桥接](../src/app/file_dialogs.rs)、[目录记忆](../src/services/preferences/dialogs.rs)、[原生选择器](../src/infra/windows/picker.rs) | 选择成功后记忆，历史目录无效时回退到下载目录 |
| `sheet.rs`、`score_view.rs`、`practice.rs` | [解析](../src/domain/score.rs)、[排版](../src/domain/notation.rs)、[练习规则](../src/domain/playback.rs) | `CueOptions`、`PlayOptions` 和速度表由领域层持有 |
| `sheet_io.rs`、`encrypt.rs`、`song_info.rs` | [文档格式](../src/domain/document.rs)、[文档服务](../src/services/document.rs) | 通过文件内容识别格式，读写上限与曲库一致 |
| `midi_import.rs` | [转换算法](../src/domain/midi_import.rs)、[导入服务](../src/services/transfer/midi.rs) | 解析、选轨、移调、量化和简谱生成独立维护 |
| `player.rs`、`midi.rs` | [播放会话与工作线程](../src/services/playback.rs)、[系统设备](../src/infra/windows/device.rs) | 自动演奏与试听保留独立线程 |
| `library.rs`、`settings.rs` | [曲库](../src/services/library.rs)、[偏好](../src/services/preferences.rs)、[存储](../src/infra/storage.rs) | 扫描使用缓存，内置谱只在首次初始化写入 |
| `win.rs`、`hotkeys.rs`、`update.rs` | [Windows](../src/infra/windows.rs)、[更新流程](../src/services/update.rs)、[安装](../src/infra/installer.rs) | 保持更新助手参数和发布文件名 |

## 4. 状态与调用

[AssistantApp](../src/app/state.rs) 负责装配六组状态。工作线程通过通道发送消息，界面线程负责应用结果。

| 状态 | 代表字段或对象 | 更新时机 |
| --- | --- | --- |
| `DocumentSession` | 路径、源格式、编辑文本、曲目信息、正文、`ParsedSheet`、修改标记 | 打开、编辑、保存和切换曲目 |
| `LibraryState` | 索引、搜索、置顶、扫描缓存、待选曲目 | 扫描结果返回、搜索和导入完成 |
| `PlaybackSession` | 两个播放器、临时音色、练习参数、按键索引 | 播放命令、文档变化、播放结束 |
| `FollowViewState` | 预览缓存、`FollowGrid`、跟谱模式、上一行与滚动状态 | 谱面变化、宽度变化、切换模式、播放定位 |
| `PreferencesState` 与各表单 | 已生效设置、设置草稿和主题回滚值 | 打开、确认或取消弹窗 |
| `ShellState` | 托盘、窗口显隐、置顶、退出标志、通知、导入导出弹窗和事件接收端 | 收到窗口、托盘、热键和后台任务事件 |

**打开乐谱**　曲库行、拖放和文件选择器提交路径。文档服务经存储模块读取文件，使用 `load_from_bytes` 得到正文，再调用 `parse_sheet`。成功后统一刷新文档、播放时间线与按键索引，并使跟谱缓存失效。读取失败时保留原文档。编辑器保留完整文本，演奏与跟谱共享同一份正文和解析结果。

**导入 MIDI**　桌面端保留选轨和试听前的转换预览，命令行保留参数解析和 JSON 报告。两端共同调用读取、解析与转换流程。桌面端确认后导入曲库，命令行写到指定路径。输入与输出冲突检查、失败报告和取消操作分别按原入口的约定处理。

**显示偏好**　主界面在绘制前后对比跟谱模式、和弦排版和琴键显示，仅保存发生变化的字段。设置窗口的草稿只在确认保存时写入。两种入口均由 [偏好服务](../src/services/preferences/display.rs) 处理。

**托盘控制**　菜单、快捷键和主窗口将播放意图交给同一个播放协调入口。暂停、继续和停止的可用性由播放状态决定。窗口聚焦、收起、唤醒和错误弹窗归桌面层。托盘隐藏时保留现有唤醒机制。

例如再修改托盘菜单时，可以直接按下面的路径定位。

| 修改内容 | 目标位置 |
| --- | --- |
| 菜单行距、快捷键对齐、当前曲名 | `app/shell/tray/menu.rs` |
| 主窗口和托盘共用的配色与字体 | `app/design/palette.rs`、`app/design/fonts.rs` |
| 桌面黑框、圆角裁切、跨屏工作区 | `infra/windows/window/popup.rs` 处理系统区域，`app/shell/tray/menu.rs` 保证背景完整覆盖窗口 |
| 主窗口、快捷键、托盘共用的暂停逻辑 | `services/playback.rs` |

## 5. 回归验收

- 保留现有工程的格式、测试与构建流程。以 [.github/workflows/ci.yml](../.github/workflows/ci.yml) 为准，重构前测试基线为 185 项。新增文档加载失败、超限保存、时间线刷新和显示偏好合并测试。
- 核对 `include_str!`、`include_bytes!` 的相对路径，覆盖字体、应用图标、协议、内置乐谱及测试用 MIDI。目录层级变化时可集中维护资源入口。
- 移动模块时检查 `pub(super)` 可见范围。跨同级目录的调用优先由父模块显式导出，确需共享时限制到 `pub(in crate::app)` 或 `pub(crate)`。迁移结束后移除临时转发。
- 运行内置谱生成检查、逐音校验及 `--import-midi` 到 `--dump` 的 TXT/DMS 回读流程。核对退出码、报告字段、音符数和源文件保护。
- 涉及窗口时，在独立测试目录验证浅色、深色、显示缩放、托盘隐藏与恢复、实际桌面圆角、选择器记忆与取消。涉及发布时，比对 ZIP 解压后的程序与独立 EXE。

将来若需要单独发布命令行工具，或让领域算法独立于 Windows 构建，可优先把已消除平台依赖的 `domain` 提取成库。现阶段保留单包，沿用当前的编译、更新和打包流程。
