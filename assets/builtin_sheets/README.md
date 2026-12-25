# 自带乐谱（内置简谱）

本目录下的 7 份默认种子为 **UTF-8 未加密文本 `.dms`**：`======` 分隔线上方是标题 / 来源 / 许可等元数据，下方是 `1=`、`bpm=` 与简谱正文。原始的 `.txt` 文件保留作参考 / 对照，不再作为默认种子；两类格式由软件按同一套解析器读取，播放时间轴完全一致。

谱面通过 `include_str!` 编译进 `IDV-Auto-Performer.exe`，首次运行时自动释放到 `乐谱/` 文件夹，不依赖外部文件。

原始 MIDI 保存在 `tools/midi_sources/`，转换配方（选轨、移调、调号、速度、来源与许可）集中在 `tools/builtin_recipes.py`，由 `tools/build_builtin_sheets.py` 可复现地生成 `.txt` / `.dms`；端到端校验由 `tools/verify_builtin_sheets.py` 完成（调用 `IDV-Auto-Performer.exe --dump` 与 MIDI 原始事件逐项比对）。

## 曲目与来源

| 文件（同名 `.txt` 对照） | 曲目 | 作曲 / 出处 | 选轨 | 音符数 | 音域（MIDI） | 调 / 速度 | 许可 |
|---|---|---|---|---|---|---|---|
| `fur_elise.dms` | 致爱丽丝（完整，双手） | 贝多芬 WoO 59 | 双手 | 905 | 48–83 | 1=C · 72 BPM | [Mutopia](https://www.mutopiaproject.org/ftp/BeethovenLv/WoO59/fur_Elise_WoO59/) · Public Domain（Breitkopf & Härtel 1888） |
| `minuet_g.dms` | G大调小步舞曲（双手） | 巴赫 BWV Anh. 114 | 双手 | 204 | 50–83 | 1=G · 140 BPM | [Mutopia](https://www.mutopiaproject.org/ftp/BachJS/BWVAnh114/anna-magdalena-04/) · Public Domain（Bach-Gesellschaft） |
| `ode_to_joy.dms` | 欢乐颂（双手） | 贝多芬 | 双手 | 238 | 48–74 | 1=G · 100 BPM | [Mutopia](https://www.mutopiaproject.org/ftp/BeethovenLv/ode/) · Public Domain（Various） |
| `prelude_c.dms` | C大调前奏曲（双手分解和弦） | 巴赫 BWV 846 | 双手 | 549 | 48–81 | 1=C · 60 BPM | [Mutopia](https://www.mutopiaproject.org/ftp/BachJS/BWV846/wtk1-prelude1/) · Public Domain（Unknown） |
| `moonlight_1.dms` | 月光奏鸣曲第一乐章（Op.27 No.2） | 贝多芬 Op.27 No.2 | 双手 | 1142 | 48–83 | 1=E · 60 BPM | [Mutopia #276](https://www.mutopiaproject.org/cgibin/piece-info.cgi?id=276) · CC BY-SA 2.5（Berners 1908, A. Winterberger 编订；Stewart Holmes 维护） |
| `pathetique_2.dms` | 悲怆奏鸣曲第二乐章（Op.13） | 贝多芬 Op.13 | 双手 | 1629 | 49–83 | 1=G# · 36 BPM | [Mutopia #295](https://www.mutopiaproject.org/cgibin/piece-info.cgi?id=295) · Public Domain（Berners 1908 / Peters 1910） |
| `ave_maria.dms` | 圣母颂（巴赫／古诺） | 古诺（冥想自巴赫 C 大调前奏曲） | 小提琴旋律 + 钢琴双手 | 1369 | 48–83 | 1=C · 66 BPM | [Mutopia #2167](https://www.mutopiaproject.org/cgibin/piece-info.cgi?id=2167) · Public Domain（Heugel 1856） |

> 许可说明：除 Public Domain（公有领域）条目外，月光一首为 Creative Commons 开放许可（CC BY-SA 2.5），再分发时需保留署名；CC BY-SA 衍生作品需以相同许可发布。原始 MIDI 页面链接与编订信息见上表与 `tools/midi_sources/README.md`。

## 转换规则（与软件解析器 / 音高基准保持一致）

- **音高基准**：`1=C` 时 `1`（中央音区，MIDI 60，C4）到 `7`（B4，MIDI 71），
  `-` / `+` 每级移动 12 个半音；与 `src/sheet.rs` 的 `midi_data.ahk` 表以及
  第五人格完整 36 键（21 白键 + 15 黑键，MIDI 48=C3 … 83=B5）使用同一 MIDI 基准。
- **五线谱 → 简谱**：按选调的大调音级换算数字，变化音按惯例记为
  `1#`（C#）、`3b`（Eb）、`4#`（F#）、`5#`（G#）、`7b`（Bb）。
- **节奏**：以四分音符为一拍，按 1/16 拍网格量化；`/` 减半、`-` 加一拍、`.` 加半拍；
  休止用越界音 `-------1<时值>` 编码（`src/sheet.rs` 会跳过该音高、仅保留时值）。
- **小节与延音**　从 MIDI 的 `FF 58` 读取拍号并输出 `meter=`，每四小节换行。跨小节音用 `&` 续接，同一音高只起音一次。旧版 DoMiSo 可能重复起音。
- **和弦**：同一时刻起的多个音（双手同时落键）写成 `( 1 3 5 )<时值>`；
  时值按到下一个起音时刻截断，不产生重叠声部。
- **音域适配**：统一整体移调八度，使尽量多的音符落在 C3–B5（MIDI 48–83，共 36 键）；
  仍超出音域的低音 / 高音按八度折叠进 48–83，**不丢音**。月光、悲怆两首整体上移八度后落在 48–83。
- **文件结构**：未加密文本 `.dms` 以 `======` 分隔：上方为注释 / 元数据（标题、来源、许可、`格式版本：1`），下方是 `1=`、`bpm=` 与简谱正文；注释段不参与演奏解析。保留的 `.txt` 参考件沿用 `#` 注释头，行内不能出现独立数字 token（否则会被当作音符解析），标题 / 来源行只保留文字与 URL。

## 重新生成 / 校验

```powershell
# 按 tools/builtin_recipes.py 中的配方重新生成全部 .txt 参考件与 .dms 种子
python tools/build_builtin_sheets.py

# 校验：每份 .dms 先与同名 .txt 的 --dump JSON 逐项比对，再与原始 MIDI 事件比对
python tools/verify_builtin_sheets.py target/release/IDV-Auto-Performer.exe
```

校验项（第五人格完整 36 键布局）：每份 `.dms` 先与同名 `.txt` 的 `--dump` JSON 逐项比对（事件、延迟、时值、按键、MIDI 事件完全一致，证明格式切换不改变时间轴），再与原始 MIDI 事件逐项比对：事件数量、每个音的延迟毫秒、时值毫秒、按键字符、`适配游戏` 计数全部一致。

## 键位映射（唯一布局）

软件只保留《第五人格》完整 36 键布局，所有音高直接映射到对应按键：

- 高音白键 `Q W E R T Y U`、高音黑键 `2 3 5 6 7`；
- 中音白键 `Z X C V B N M`、中音黑键 `S D G H J`；
- 低音白键 `, . / I O P [`、低音黑键 `L ; 9 0 -`（`I` 为英文字母 I）。

七份谱面在该布局下均为 100% 适配（`note_count == fit_count`）。
