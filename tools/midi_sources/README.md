# 内置乐谱的原始 MIDI 来源

以下 MIDI 均取自 [Mutopia Project](https://www.mutopiaproject.org/) 的公有领域或开放许可条目，
用于 `tools/build_builtin_sheets.py` 转换为 `assets/builtin_sheets/*.txt` / `*.dms`，并由
`tools/verify_builtin_sheets.py` 校验。选轨、移调、调号、速度等配方见 `tools/builtin_recipes.py`；
曲目说明与许可署名详见 `assets/builtin_sheets/README.md`。

| 文件 | 曲目 | Mutopia 页面 / MIDI | 许可与版本 |
|---|---|---|---|
| `fur_elise.mid` | 贝多芬《致爱丽丝》WoO 59 | [目录](https://www.mutopiaproject.org/ftp/BeethovenLv/WoO59/fur_Elise_WoO59/) | Public Domain（Breitkopf & Härtel 1888） |
| `minuet_g.mid` | 巴赫《G 大调小步舞曲》BWV Anh. 114 | [目录](https://www.mutopiaproject.org/ftp/BachJS/BWVAnh114/anna-magdalena-04/) | Public Domain（Bach-Gesellschaft） |
| `ode_to_joy.mid` | 贝多芬《欢乐颂》 | [目录](https://www.mutopiaproject.org/ftp/BeethovenLv/ode/) | Public Domain（Various） |
| `prelude_c.mid` | 巴赫《C 大调前奏曲》BWV 846 | [目录](https://www.mutopiaproject.org/ftp/BachJS/BWV846/wtk1-prelude1/) | Public Domain（Unknown） |
| `moonlight_1.mid` | 贝多芬《月光奏鸣曲》Op.27 No.2 第一乐章 | [页面 #276](https://www.mutopiaproject.org/cgibin/piece-info.cgi?id=276)（取自 `moonlight-mids.zip` 内 `moonlight1.mid`） | CC BY-SA 2.5（Berners 1908, A. Winterberger 编订；Stewart Holmes 维护） |
| `pathetique_2.mid` | 贝多芬《悲怆奏鸣曲》Op.13 第二乐章 | [MIDI](https://www.mutopiaproject.org/ftp/BeethovenLv/O13/pathetique-2/pathetique-2.mid) · [页面 #295](https://www.mutopiaproject.org/cgibin/piece-info.cgi?id=295) | Public Domain（Berners 1908 / Peters 1910） |
| `ave_maria_gounod.mid` | 古诺《圣母颂》（冥想自巴赫 C 大调前奏曲） | [MIDI](https://www.mutopiaproject.org/ftp/GounodC/AveMaria-PianoViolin/AveMaria-PianoViolin.mid) · [页面 #2167](https://www.mutopiaproject.org/cgibin/piece-info.cgi?id=2167) | Public Domain（Heugel 1856） |

## 许可备注

- Public Domain 条目可自由使用；CC BY-SA 2.5 条目需保留署名与来源链接，CC BY-SA 衍生作品须以相同许可发布。
- 月光、悲怆、圣母颂等原曲为多声部 / 多乐器编曲，内置谱按 `tools/builtin_recipes.py` 选定的
  轨道转换为简谱；圣母颂保留小提琴旋律与钢琴双手。
