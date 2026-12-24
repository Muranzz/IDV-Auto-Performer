#!/usr/bin/env python3
"""End-to-end verification of the bundled jianpu sheets.

For each recipe:
  1. recompute the expected keyboard events straight from the source MIDI
     (same note grouping rules as tools/midi_to_jianpu.py);
  2. run the built Rust binary `--dump` on the bundled .txt in three layouts:
       - Genshin mode, ignore black keys (default baseline);
       - Genshin mode, smart black-key snapping (all notes playable);
       - Identity V mode with 15 black keys enabled (36-key layout);
  3. compare event count, delays, durations, keys and fit counts.

Usage: python tools/verify_builtin_sheets.py [path/to/Domiso-Genshin.exe]
"""
import json
import os
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import midi_to_jianpu as conv

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MIDI_DIR = os.path.join(ROOT, "tools", "midi_sources")
SHEET_DIR = os.path.join(ROOT, "assets", "builtin_sheets")

RECIPES = [
    {
        "name": "fur_elise_theme.txt",
        "midi": "fur_elise.mid",
        "track": "upper",
        "mode": "block",
        "start_beat": 0.0,
        "end_beat": 24.0,
        "transpose": -12,
        "key": "C",
        "bpm": 72,
    },
    {
        "name": "minuet_g.txt",
        "midi": "minuet_g.mid",
        "track": "both",
        "mode": "block",
        "start_beat": None,
        "end_beat": None,
        "transpose": 0,
        "key": "G",
        "bpm": 140,
    },
    {
        "name": "ode_to_joy.txt",
        "midi": "ode_to_joy.mid",
        "track": "both",
        "mode": "block",
        "start_beat": None,
        "end_beat": None,
        "transpose": 0,
        "key": "G",
        "bpm": 100,
    },
    {
        "name": "prelude_c.txt",
        "midi": "prelude_c.mid",
        "track": "both",
        "mode": "block",
        "start_beat": None,
        "end_beat": None,
        "transpose": 0,
        "key": "C",
        "bpm": 60,
    },
]

GENSHIN_MAP = {
    48: "z", 50: "x", 52: "c", 53: "v", 55: "b", 57: "n", 59: "m",
    60: "a", 62: "s", 64: "d", 65: "f", 67: "g", 69: "h", 71: "j",
    72: "q", 74: "w", 76: "e", 77: "r", 79: "t", 81: "y", 83: "u",
}
# Identity V full 36-key layout (black keys enabled) from src/sheet.rs.
IDV_MAP = {
    48: ",", 49: "l", 50: ".", 51: ";", 52: "/", 53: "i", 54: "9",
    55: "o", 56: "0", 57: "p", 58: "-", 59: "]",
    60: "z", 61: "s", 62: "x", 63: "d", 64: "c", 65: "v", 66: "g",
    67: "b", 68: "h", 69: "n", 70: "j", 71: "m",
    72: "q", 73: "2", 74: "w", 75: "3", 76: "e", 77: "r", 78: "5",
    79: "t", 80: "6", 81: "y", 82: "7", 83: "u",
}


def expected_events(recipe):
    division, tracks = conv.parse_midi(os.path.join(MIDI_DIR, recipe["midi"]))
    per_track = [conv.track_notes(t, division) for t in tracks]
    melodic = [i for i, ns in enumerate(per_track) if ns]
    if recipe["track"] == "upper":
        sel = melodic[:1]
    elif recipe["track"] == "both":
        sel = melodic[:2]
    else:
        sel = melodic
    notes = []
    for ti in sel:
        for on, dur, pitch in per_track[ti]:
            if recipe["start_beat"] is not None and on < recipe["start_beat"] - 1e-9:
                continue
            if recipe["end_beat"] is not None and on >= recipe["end_beat"] - 1e-9:
                continue
            notes.append((on, dur, pitch))
    if recipe["start_beat"] is not None:
        notes = [(on - recipe["start_beat"], d, p) for on, d, p in notes]
    shift = recipe["transpose"]
    folded_notes = []
    for on, d, p in notes:
        q = p + shift
        while q < 48:
            q += 12
        while q > 83:
            q -= 12
        folded_notes.append((on, d, q))
    notes = folded_notes
    bpm = recipe["bpm"]
    key = recipe["key"]
    beat_ms = round(60000.0 / bpm * 100.0) / 100.0  # AHK-style 2-dp rounding
    groups = conv.build_groups(notes, 16, recipe["mode"])
    events = []
    for start, dur, pitches in groups:
        delay = round(start * beat_ms)
        time_ms = round(dur * beat_ms)
        for p in pitches:
            events.append((delay, time_ms, p))
    return events, key, bpm, len(notes)


def expected_key(p, layout, key_name):
    if layout == "genshin_ignore":
        return GENSHIN_MAP.get(p)
    if layout == "genshin_smart":
        k = GENSHIN_MAP.get(p)
        if k:
            return k
        rel = (p - (60 + ((conv.KEY_PC[key_name] - 60) % 12))) % 12
        acc = conv.CHROMATIC[rel][1]
        return GENSHIN_MAP.get(p - 1 if acc == "b" else p + 1)
    if layout == "idv_black":
        return IDV_MAP.get(p)
    raise ValueError(layout)


def dump(exe, sheet, flags):
    with tempfile.TemporaryDirectory() as td:
        out = os.path.join(td, "dump.json")
        cmd = [exe, "--dump", sheet, out] + flags
        subprocess.run(cmd, check=True)
        with open(out, encoding="utf-8") as f:
            return json.load(f)


def main():
    exe = sys.argv[1] if len(sys.argv) > 1 else os.path.join(
        ROOT, "target", "release", "Domiso-Genshin.exe")
    exe = os.path.abspath(exe)
    failures = []
    for recipe in RECIPES:
        sheet = os.path.join(SHEET_DIR, recipe["name"])
        events, key_name, bpm, n_notes = expected_events(recipe)
        print(f"=== {recipe['name']} (1={key_name}, bpm={bpm}, {n_notes} MIDI notes -> {len(events)} events)")
        layouts = [
            ("genshin_ignore", [], "原神/忽略黑键"),
            ("genshin_smart", ["--mode=genshin", "--blackmode=3"], "原神/智能升降"),
            ("idv_black", ["--mode=idv", "--idv-blackkeys"], "第五人格/15键黑键"),
        ]
        for layout, flags, label in layouts:
            data = dump(exe, sheet, flags)
            got = data["genshin"]
            exp_keys = [expected_key(p, layout, key_name) for _, _, p in events]
            ok = True
            reasons = []
            if len(got) != len(events):
                ok = False
                reasons.append(f"event count {len(got)} != {len(events)}")
            for i, ((delay, time_ms, _), g) in enumerate(zip(events, got)):
                if abs(g[0] - delay) > 1 or abs(g[1] - time_ms) > 1 or g[2] != exp_keys[i]:
                    ok = False
                    reasons.append(f"event#{i}: got {g} expected ({delay},{time_ms}),{exp_keys[i]}")
                    if len(reasons) > 3:
                        break
            fit = sum(1 for k in exp_keys if k is not None)
            if data["genshin_fit_count"] != fit or data["note_count"] != len(events):
                ok = False
                reasons.append(
                    f"fit/count {data['genshin_fit_count']}/{data['note_count']} != {fit}/{len(events)}")
            status = "OK" if ok else "FAIL " + "; ".join(reasons)
            print(f"  [{label}] {data['status']} -> {status}")
            if not ok:
                failures.append((recipe["name"], layout, reasons))
    if failures:
        print(f"\n{len(failures)} layout check(s) FAILED")
        sys.exit(1)
    print("\nALL CHECKS PASSED")


if __name__ == "__main__":
    main()