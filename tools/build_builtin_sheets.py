#!/usr/bin/env python3
"""Regenerate the bundled `.txt` reference sheets and plain-text `.dms` seeds.

This is the single reproducible path from the source MIDIs in `tools/midi_sources/`
to the assets in `assets/builtin_sheets/`. Recipe metadata (track selection,
transpose, key, BPM, source URL and license) lives in `tools/builtin_recipes.py`,
shared with `verify_builtin_sheets.py`.

Usage:
    python tools/build_builtin_sheets.py [--check]

`--check` compares the regenerated text against the files on disk and exits
non-zero on drift (used by CI / before release); without it, the files are
written in place.
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import midi_to_jianpu as conv
from builtin_recipes import RECIPES

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MIDI_DIR = os.path.join(ROOT, "tools", "midi_sources")
SHEET_DIR = os.path.join(ROOT, "assets", "builtin_sheets")

DIVIDER = "=============================="


def selected_tracks(recipe, per_track):
    melodic = [i for i, ns in enumerate(per_track) if ns]
    if recipe["tracks"] is not None:
        return [ti for ti in recipe["tracks"] if per_track[ti]]
    mode = recipe["track"]
    if mode == "upper":
        return melodic[:1]
    if mode == "lower":
        return melodic[1:2] if len(melodic) > 1 else melodic[:1]
    if mode == "both":
        return melodic[:2]
    return melodic


def build_groups(recipe):
    division, tracks = conv.parse_midi(os.path.join(MIDI_DIR, recipe["midi"]))
    per_track = [conv.track_notes(t, division) for t in tracks]
    sel = selected_tracks(recipe, per_track)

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
    kept, dropped, folded = [], 0, 0
    for on, dur, pitch in notes:
        p = pitch + shift
        while p < 48:
            p += 12
            folded += 1
        while p > 83:
            p -= 12
            folded += 1
        if 48 <= p <= 83:
            kept.append((on, dur, p))
        else:
            dropped += 1

    groups = conv.build_groups(kept, 16, recipe["mode"])
    pitches = [p for _, _, p in kept]
    stats = {
        "tracks": sel,
        "notes": len(kept),
        "dropped": dropped,
        "folded": folded,
        "range": f"{min(pitches)}..{max(pitches)}" if pitches else "-",
        "onsets": len(groups),
    }
    return groups, stats, conv.meter_map(tracks, division, recipe["start_beat"])


def render_txt(recipe, groups, meters):
    return conv.render(
        groups,
        recipe["key"],
        recipe["bpm"],
        recipe["title"],
        recipe["source"],
        recipe["license"],
        meters,
    )


def body_from_txt(txt_text):
    """Return the playable body: keep the `1=` / `bpm=` header lines and the
    score body, dropping only the leading `#` comment lines."""
    lines = txt_text.split("\n")
    for i, line in enumerate(lines):
        if line.startswith("1="):
            return "\n".join(lines[i:]).strip("\n") + "\n"
    raise RuntimeError("no 1= header in rendered text")


def render_dms(recipe, body):
    comment = (
        f"标题：{recipe['title']}\n"
        f"来源：{recipe['source']}\n"
        f"许可：{recipe['license']}\n"
        "格式版本：1\n"
    )
    return f"{comment}{DIVIDER}\n{body}"


def main():
    check = "--check" in sys.argv
    drift = []
    for recipe in RECIPES:
        groups, stats, meters = build_groups(recipe)
        txt = render_txt(recipe, groups, meters)
        body = body_from_txt(txt)
        dms = render_dms(recipe, body)

        txt_path = os.path.join(SHEET_DIR, f"{recipe['slug']}.txt")
        dms_path = os.path.join(SHEET_DIR, f"{recipe['slug']}.dms")

        if check:
            for path, text in ((txt_path, txt), (dms_path, dms)):
                with open(path, encoding="utf-8", newline="\n") as f:
                    current = f.read()
                if current != text:
                    drift.append(os.path.relpath(path, ROOT))
            print(f"{recipe['slug']}: {stats}")
        else:
            with open(txt_path, "w", encoding="utf-8", newline="\n") as f:
                f.write(txt)
            with open(dms_path, "w", encoding="utf-8", newline="\n") as f:
                f.write(dms)
            print(f"{recipe['slug']}: {stats}")

    if check:
        if drift:
            print("\nDRIFT in: " + ", ".join(drift))
            sys.exit(1)
        print("\nAll bundled sheets match the recipes.")


if __name__ == "__main__":
    main()
