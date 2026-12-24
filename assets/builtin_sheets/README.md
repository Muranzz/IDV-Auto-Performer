# 自带乐谱（内置简谱）

本目录下的 4 份 `.txt` 谱面通过 `include_str!` 编译进 `IDV-Auto-Performer.exe`，首次运行时自动释放到 `乐谱/` 文件夹，不依赖外部文件。

全部取自 [Mutopia Project](https://www.mutopiaproject.org/) 的 **Public Domain**
（公有领域）条目，原始 MIDI 保存在 `tools/midi_sources/`，格式转换由
`tools/midi_to_jianpu.py` 完成，端到端校验由 `tools/verify_builtin_sheets.py`
完成（调用 `IDV-Auto-Performer.exe --dump` 与 MIDI 原始事件逐项比对）。

| 文件 | 曲目 | 作曲 | 原谱 / 许可 | 音符数 | 音域（MIDI） | 调 / 速度 |
|---|---|---|---|---|---|---|
| `fur_elise_theme.txt` | 致爱丽丝（主题节选，右手旋律） | 贝多芬 WoO 59 | [Mutopia](https://www.mutopiaproject.org/ftp/BeethovenLv/WoO59/fur_Elise_WoO59/) · Public Domain（Breitkopf & Härtel 1888） | 67 | 48–76 | 1=C · 72 BPM |
| `minuet_g.txt` | G大调小步舞曲（双手） | 巴赫 BWV Anh. 114 | [Mutopia](https://www.mutopiaproject.org/ftp/BachJS/BWVAnh114/anna-magdalena-04/) · Public Domain（Bach-Gesellschaft） | 204 | 50–83 | 1=G · 140 BPM |
| `ode_to_joy.txt` | 欢乐颂（双手） | 贝多芬 | [Mutopia](https://www.mutopiaproject.org/ftp/BeethovenLv/ode/) · Public Domain | 238 | 48–74 | 1=G · 100 BPM |
| `prelude_c.txt` | C大调前奏曲（双手分解和弦） | 巴赫 BWV 846 | [Mutopia](https://www.mutopiaproject.org/ftp/BachJS/BWV846/wtk1-prelude1/) · Public Domain | 549 | 48–81 | 1=C · 60 BPM |

## 转换规则（与软件解析器 / 音高基准保持一致）

- **音高基准**：`1=C` 时 `1`（中央音区，MIDI 60，C4）到 `7`（B4，MIDI 71），
  `-` / `+` 每级移动 12 个半音；与 `src/sheet.rs` 的 `midi_data.ahk` 表以及
  第五人格完整 36 键（21 白键 + 15 黑键，MIDI 48=C3 … 83=B5）使用同一 MIDI 基准。
- **五线谱 → 简谱**：按 `1=G` / `1=C` 的大调音级换算数字，变化音按惯例记为
  `1#`（C#）、`3b`（Eb）、`4#`（F#）、`5#`（G#）、`7b`（Bb）。
- **节奏**：以四分音符为一拍，按 1/16 拍网格量化；`/` 减半、`-` 加一拍、`.` 加半拍；
  休止用越界音 `-------1<时值>` 编码（`src/sheet.rs` 会跳过该音高、仅保留时值）。
- **和弦**：同一时刻起的多个音（双手同时落键）写成 `( 1 3 5 )<时值>`；
  时值按到下一个起音时刻截断，不产生重叠声部。
- **音域适配**：统一整体移调八度，使尽量多的音符落在 C3–B5（MIDI 48–83，共 36 键）；
  仍超出音域的低音/高音按八度折叠进 48–83，**不丢音**。致爱丽丝主题为 1=C 的
  A 小调片段，整体移低八度后正好落在 48–76。
- **文件头**：DoMiSo 没有注释语法，头部 `#` 行内不能出现独立数字 token
  （否则会被当作音符解析），因此标题/来源行只保留文字与 URL。

## 重新生成 / 校验

```powershell
python tools/midi_to_jianpu.py tools/midi_sources/fur_elise.mid assets/builtin_sheets/fur_elise_theme.txt `
  --title "致爱丽丝（主题节选）" --track upper --mode block --start-beat 0 --end-beat 24 `
  --transpose -12 --key C --bpm 72
# 其余 3 份见 tools/verify_builtin_sheets.py 中的 RECIPES 参数
python tools/verify_builtin_sheets.py target/release/IDV-Auto-Performer.exe
```

校验项（第五人格完整 36 键布局）：
事件数量、每个音的延迟毫秒、时值毫秒、按键字符、`适配游戏` 计数全部与原始 MIDI 一致。

## 键位映射（唯一布局）

软件只保留《第五人格》完整 36 键布局，所有音高直接映射到对应按键：

- 高音白键 `Q W E R T Y U`、高音黑键 `2 3 5 6 7`；
- 中音白键 `Z X C V B N M`、中音黑键 `S D G H J`；
- 低音白键 `, . / I O P [`、低音黑键 `L ; 9 0 -`（`I` 为英文字母 I）。

四份谱面在该布局下均为 100% 适配（`note_count == fit_count`）。