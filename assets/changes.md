# Changes

IDV Auto Performer · 第五人格演奏助手

## v1.1.1

### 跟谱与排版

- 五线谱改用内嵌 Bravura 制谱字体绘制，谱号、调号、符头与符干的位置更规整；简谱和五线谱都按拍分组，播放时高亮当前音符或休止符。
- 简谱和弦默认纵排，点「和弦 · 纵排」可切换为横排，超过 6 音的和弦仍横排。变速切开的延音和静音在同一小节内合并显示，播放仍按每次速度变化推进。
- 开启自动滚动后，当前行会尽量保持在谱面中央，首尾受滚动范围限制；五线谱和简谱都可点击音符、和弦或休止符定位，悬停查看准确时间。
- 改进 36 键 MIDI 多声部导入：智能选轨、通道筛选和三种声部模式的拆分更贴近原曲，重奏与踏板余音的处理更可预期。

### 界面与字体

- 窗口标题和乐谱详情曲名改用「汉仪第五人格体」，正文优先系统中文字体，缺字回退「华康POP1体W5-简体」，五线谱使用内嵌 Bravura。
- 工程按 domain / infra / services / app 四层重组，行为不变，便于后续维护和定位问题。

### 升级说明

下载 `IDV-Auto-Performer.exe`，或解压 `IdentityVAutoPerformer.zip`。升级前请从托盘退出旧版，再替换程序文件，保留原目录中的 `setting.ini` 和 `乐谱` 文件夹。沿用旧配置时，已有开关状态保持不变。

## v1.1.0

### 演奏与跟谱

- 新增五线谱、数字简谱和按键映射三种跟谱视图。点击音符或休止符即可定位，五线谱播放时仅高亮音符，密集按键和弦自动换行。
- 支持 0.5 至 2 倍速、暂停、拖动进度、分段练习与循环。切换练习段时同步更新播放位置和待播放音符。
- 底部 36 键支持点击试音，黑白键按下统一使用玫红色。按键预测和长按区分默认关闭，可在「设置 → 按键预测」中开启。

### 乐谱与导入导出

- MIDI 导入实验版支持点击选取或拖入文件，提供智能选轨、通道筛选、三种声部模式、速度变化、三连音和延音踏板处理。转换结果会回读校验，建议先试听再演奏。
- 支持可编辑的 UTF-8 文本 DMS。加密和未加密导出均可预览大小、修改文件名和目录。副本包含未保存的编辑，同名自动编号。加密格式的标题与备注仍为明文。
- 乐谱库支持搜索、收藏、最近打开、双击试听和右键管理。删除乐谱前会确认，文件移至 Windows 回收站。新安装内置 7 份乐谱，曲目与许可见仓库内的 `assets/builtin_sheets/README.md`。
- 设置保持双栏布局，支持按分类恢复默认值、主题预览和 MIDI 导入偏好。修复试音松键干扰、跟谱滚动漏绘和命令行输出路径冲突。

### 升级说明

下载 `IDV-Auto-Performer.exe`，或解压 `IdentityVAutoPerformer.zip`。升级前请从托盘退出旧版，再替换程序文件，保留原目录中的 `setting.ini` 和 `乐谱` 文件夹。沿用旧配置时，已有开关状态保持不变。

## v1.0.0

首个公开版本（IDV Auto Performer / 第五人格演奏助手）。

- 完整的《第五人格》36 键布局（21 白键 + 15 黑键，MIDI 48–83 全半音直接映射），支持长按、和弦、连音、琶音与回退
- 自动查找 `dwrg.exe` 窗口并演奏：`F9` 开始/停止、`F10` 暂停/继续、`F8` 停止；全局模式下切到其他窗口仍继续发送按键
- 乐谱文件夹：递归扫描、导入、搜索、置顶收藏，支持 `.txt` 简谱与 `.dms` 加密谱面（UTF-16LE 可与原版 DoMiSo 互读）
- 内置 MIDI 试听；启动音效开启时只播放一个短促单音
- 设置面板：日志级别、自动更新、全局模式、非管理员模式、启动音效、关闭主窗口行为（最小化到托盘 / 直接退出），选项统一为圆角行卡片样式
- 自定义圆角标题栏与柔和投影，可自由缩放；置顶按钮默认关闭、点击切换；顶部显示《第五人格》运行状态
- 系统托盘：显示/隐藏随窗口状态切换，试听、打开乐谱文件夹、GitHub 主页、更新历史；单实例保护
- 界面文字统一使用内嵌「华康POP1体W5-简体」
- 自动更新：每日检查 GitHub Releases，下载按「直连 → 国内代理」回退并校验 SHA-256
- First public release of IDV Auto Performer: full 36-key Identity V layout, sheet library, MIDI preview and startup chime, tray integration, embedded CJK UI font and GitHub Releases auto-update with proxy fallback

## v0.99.8

- 添加了长按支持，现在按键时间与音符长度一致
- Added support for long presses, now key press times match note lengths
- 更新了升级镜像
- Updated upgrade mirror
- 更新了编译工具链，减少了一半的发布体积
- Updated compile toolchain to reduce release size by half

## v0.99.7b

- 增加乐器选择菜单宽度
- 扩展了和弦语法
- 新增连音语法
- 新增琶音语法

## v0.99.6

- 修改音符时值为浮点数计算，解决了拍子时值量化误差的积累问题
- Note time values are now calculated as floating point numbers, solving the problem of accumulating quantization errors in beat time values
- 增加了拍子统计，自动统计拍子数，方便对齐节拍
- Beat count statistics have been added, automatically counting the number of beats and making it easier for you to align the beats
- 增加了一个设置面板，右键单击任务栏图标进入设置
- A settings panel has been added, right-click on the taskbar icon to enter settings
- 增加对于没有midi输出的系统的支持，无midi输出的系统可以演奏，仅无法试听
- Add support for systems without midi output, systems without midi output will only not be able to "listen"

## v0.99.5

- 取消了模拟按键的延迟，现在和弦的每个音符将会同时响应
- The key simulation delay has been removed and each note of the chord will now respond simultaneously

## v0.99.4

- 现在更新源将会自动选择
- The update source will now be automatically selected

## v0.99.3

- 修复了试听音色保存的问题，之前在音色为第一种时退出会发生问题
- Fixed the problem of saving instruments settings, which previously occurred when the instruments was the first one to exit
- 现在导入谱面的同时就会自动解析音符了，之前为试听或演奏开始才解析
- The notes are now automatically resolved when importing a sheet, instead of only at the beginning of listening or playing.
- 增加了免费示例谱面
- Added free sample sheets

## v0.99.2

- 添加了选择试听音色的功能
- Now you can choose the instrument for listening

## v0.99.0

- 添加了多游戏支持
- Added support for multiple games
- 添加了日志系统
- Added logging system
- 添加了自动更新功能
- Added automatic update function
- 更改了按键名称
- Changed button names
- 添加了音符统计，显示在状态栏
- Added note statistics to the status bar
- 添加了开场音乐开关，可以关闭开场播放的音乐
- Added opening music switch, you can turn off the music played at the beginning now
- 添加了清净开场开关，打开软件可以自动清空编辑栏
- Added a clean opening switch, it could clear the editor when you open the software now
- 添加了非管理员模式，方便编辑和试听
- Added non-admin mode, convenient for editing and auditioning
- 修复了试听按键的状态在播放完成后不会自动恢复的问题
- Fix the problem that the status of the listen button will not be restored automatically after the playback is finished

## v0.4

- 添加谱面加密发布功能
- Add the function of encrypting the numbered musical notation
- 添加自动请求管理员权限功能
- Add the function of requesting administrator permission automatically

## v0.32A

- 修复括号和弦的时值会错误的受到上一个括号和弦时值的影响的问题
- Fix the problem that the time of bracketed chords is wrongly affected by the time of the previous bracketed chord

## v0.31A

- 修复快捷键功能异常的问题
- Fix the problem of abnormal shortcut key function

## v0.3A

- 添加F9为开始快捷键
- Added F9 as the start shortcut key
- 更改标题颜色，以便与手搓版区分
- Change the title color to distinguish it from the manual version

## v0.2A

- 重写了UI
- Rewrote the UI
- 特别版初版，附带自动演奏功能
- first special edition with auto-play function

## v0.1a Alpha 

- 添加一个停止按钮
- Add a stop button
- 添加点击托盘图标激活主窗体功能
- Add a tray icon to activate the main form
- 添加一个窗口置顶按钮
- Added a window top button
- 略微更改了标题栏的交互
- Slightly changed the interaction of the title bar

## v0.1 Alpha

- 第一个demo发布
- First demo released
