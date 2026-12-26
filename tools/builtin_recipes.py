#!/usr/bin/env python3
"""Built-in sheet recipes, shared by the generator and the verifier.

Each entry describes one bundled sheet: which source MIDI it comes from, how the
tracks are selected, the octave shift / key / BPM used when converting to jianpu,
and the metadata stamped into the `.dms` comment and the legacy `.txt` header.

Field semantics match `tools/midi_to_jianpu.py` and `tools/verify_builtin_sheets.py`:

* `track`   : `upper` / `lower` / `both` / `all` (mutually exclusive with `tracks`)
* `tracks`  : explicit original MIDI track indices (0-based), overrides `track`
* `transpose`: whole-octave semitone shift applied before folding to 48..83
* `start_beat` / `end_beat`: keep only notes with onsets in `[start, end)`
* `key` / `bpm`: locked header values; `mode`: `block` / `melody`
"""

# One entry per bundled sheet. Order here mirrors the order in
# `src/services/library/builtin.rs` (BUILTIN_SHEETS) and its legacy `.txt` test array.
RECIPES = [
    {
        "slug": "fur_elise",
        "title": "致爱丽丝",
        "file_name": "致爱丽丝.dms",
        "midi": "fur_elise.mid",
        "source": "https://www.mutopiaproject.org/ftp/BeethovenLv/WoO59/fur_Elise_WoO59/",
        "license": "Public Domain（Breitkopf & Härtel 1888）",
        "track": "both",
        "tracks": None,
        "mode": "block",
        "start_beat": None,
        "end_beat": None,
        "transpose": 0,
        "key": "C",
        "bpm": 72,
    },
    {
        "slug": "minuet_g",
        "title": "G大调小步舞曲",
        "file_name": "G大调小步舞曲.dms",
        "midi": "minuet_g.mid",
        "source": "https://www.mutopiaproject.org/ftp/BachJS/BWVAnh114/anna-magdalena-04/",
        "license": "Public Domain（Bach-Gesellschaft）",
        "track": "both",
        "tracks": None,
        "mode": "block",
        "start_beat": None,
        "end_beat": None,
        "transpose": 0,
        "key": "G",
        "bpm": 140,
    },
    {
        "slug": "ode_to_joy",
        "title": "欢乐颂",
        "file_name": "欢乐颂.dms",
        "midi": "ode_to_joy.mid",
        "source": "https://www.mutopiaproject.org/ftp/BeethovenLv/ode/",
        "license": "Public Domain（Various）",
        "track": "both",
        "tracks": None,
        "mode": "block",
        "start_beat": None,
        "end_beat": None,
        "transpose": 0,
        "key": "G",
        "bpm": 100,
    },
    {
        "slug": "prelude_c",
        "title": "C大调前奏曲（BWV 846）",
        "file_name": "C大调前奏曲（BWV 846）.dms",
        "midi": "prelude_c.mid",
        "source": "https://www.mutopiaproject.org/ftp/BachJS/BWV846/wtk1-prelude1/",
        "license": "Public Domain（Unknown）",
        "track": "both",
        "tracks": None,
        "mode": "block",
        "start_beat": None,
        "end_beat": None,
        "transpose": 0,
        "key": "C",
        "bpm": 60,
    },
    {
        "slug": "moonlight_1",
        "title": "月光奏鸣曲第一乐章（Op.27 No.2）",
        "file_name": "月光奏鸣曲第一乐章（Op.27 No.2）.dms",
        "midi": "moonlight_1.mid",
        "source": "https://www.mutopiaproject.org/cgibin/piece-info.cgi?id=276",
        "license": "Creative Commons Attribution-ShareAlike 2.5（Berners 1908, A. Winterberger 编订；Stewart Holmes 维护）",
        "track": "both",
        "tracks": None,
        "mode": "block",
        "start_beat": None,
        "end_beat": None,
        "transpose": 12,
        "key": "E",
        "bpm": 60,
    },
    {
        "slug": "pathetique_2",
        "title": "悲怆奏鸣曲第二乐章（Op.13）",
        "file_name": "悲怆奏鸣曲第二乐章（Op.13）.dms",
        "midi": "pathetique_2.mid",
        "source": "https://www.mutopiaproject.org/cgibin/piece-info.cgi?id=295",
        "license": "Public Domain（Berners 1908 / Peters 1910）",
        "track": "both",
        "tracks": None,
        "mode": "block",
        "start_beat": None,
        "end_beat": None,
        "transpose": 12,
        "key": "G#",
        "bpm": 36,
    },
    {
        "slug": "ave_maria",
        "title": "圣母颂（巴赫／古诺）",
        "file_name": "圣母颂（巴赫／古诺）.dms",
        "midi": "ave_maria_gounod.mid",
        "source": "https://www.mutopiaproject.org/cgibin/piece-info.cgi?id=2167",
        "license": "Public Domain（Heugel 1856）",
        "track": "all",
        "tracks": None,
        "mode": "block",
        "start_beat": None,
        "end_beat": None,
        "transpose": 0,
        "key": "C",
        "bpm": 66,
    },
]
