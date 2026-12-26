#!/usr/bin/env python3
"""Convert a standard MIDI file (piano score) into jianpu text for 第五人格演奏助手.

The output follows the syntax understood by `src/domain/score/parser.rs`:
  * `1=C` / `1=G` ... key marker (base octave C4..B4, MIDI 60..71);
  * `bpm=<n>` tempo marker (only 30 < bpm < 600 takes effect);
  * digits 1-7, `+` / `-` octave prefixes, `#` / `b` accidentals;
  * duration markers `/` (halve), `-` (+1 beat), `.` (add half of last);
  * chords `( 1 3 5 )<dur>` for simultaneous notes;
  * a rest is encoded as an out-of-range note (`-------1<dur>`) which the
    parser emits as pure delay (out-of-range pitch is skipped, duration kept).

Pitch baseline: MIDI 60 = C4, matching Identity V's complete 36-key layout
(21 white keys + 15 black keys, 48=C3 ... 83=B5).
Notes outside 48..83 after the octave shift are dropped (reported on stderr).

Usage:
  python tools/midi_to_jianpu.py --inspect <input.mid>
  python tools/midi_to_jianpu.py <input.mid> <output.txt> --title T \
      --track both --start-beat 0 --end-beat 24 [--key C] [--bpm 72] \
      [--transpose -12] [--mode block|melody] [--source URL] [--license TEXT]
"""
import argparse
import struct
import sys
from collections import defaultdict


# ---------------------------------------------------------------------------
# Minimal Standard MIDI File parser
# ---------------------------------------------------------------------------

def read_vlq(data, i):
    value = 0
    while True:
        b = data[i]
        i += 1
        value = (value << 7) | (b & 0x7F)
        if not (b & 0x80):
            return value, i


def parse_midi(path):
    data = open(path, "rb").read()
    assert data[:4] == b"MThd", "not a MIDI file"
    hdr_len = struct.unpack(">I", data[4:8])[0]
    fmt, ntrks, division = struct.unpack(">HHH", data[8:14])
    i = 8 + hdr_len
    tracks = []
    for _ in range(ntrks):
        assert data[i:i + 4] == b"MTrk", "bad track chunk"
        length = struct.unpack(">I", data[i + 4:i + 8])[0]
        body = data[i + 8:i + 8 + length]
        i += 8 + length
        tracks.append(parse_track(body))
    return division, tracks


def parse_track(body):
    events = []
    i = 0
    tick = 0
    running = None
    while i < len(body):
        delta, i = read_vlq(body, i)
        tick += delta
        status = body[i]
        if status & 0x80:
            i += 1
            if status < 0xF0:
                running = status
        else:
            status = running
        if status == 0xFF:
            meta_type = body[i]
            i += 1
            length, i = read_vlq(body, i)
            payload = body[i:i + length]
            i += length
            if meta_type == 0x51 and length == 3:
                us = (payload[0] << 16) | (payload[1] << 8) | payload[2]
                events.append(("tempo", tick, us))
            elif meta_type == 0x58 and length >= 2 and payload[0] and payload[1] <= 6:
                events.append(("meter", tick, (payload[0], 1 << payload[1])))
            elif meta_type == 0x03:
                events.append(("name", tick, payload.decode("latin1", "replace")))
            elif meta_type == 0x2F:
                break
        elif status in (0xF0, 0xF7):
            length, i = read_vlq(body, i)
            i += length
        else:
            high = status & 0xF0
            if high in (0xC0, 0xD0):
                i += 1
            else:
                d1, d2 = body[i], body[i + 1]
                i += 2
                if high == 0x90 and d2 > 0:
                    events.append(("on", tick, status & 0x0F, d1, d2))
                elif high == 0x80 or (high == 0x90 and d2 == 0):
                    events.append(("off", tick, status & 0x0F, d1, d2))
    return events


def track_notes(track, division):
    """Return (onset_beats, duration_beats, pitch) notes of one track."""
    active = {}
    notes = []
    for ev in track:
        if ev[0] == "on":
            _, tick, ch, pitch, vel = ev
            active.setdefault((ch, pitch), []).append(tick)
        elif ev[0] == "off":
            _, tick, ch, pitch, _ = ev
            stack = active.get((ch, pitch))
            if stack:
                start = stack.pop(0)
                if tick > start:
                    notes.append((start / division, (tick - start) / division, pitch))
    notes.sort(key=lambda n: (n[0], n[2]))
    return notes


def midi_bpm(tracks):
    for tr in tracks:
        for ev in tr:
            if ev[0] == "tempo" and ev[2] > 0:
                return round(60000000 / ev[2], 2)
    return 120.0


# ---------------------------------------------------------------------------
# Jianpu helpers
# ---------------------------------------------------------------------------

MAJOR_SCALE = [0, 2, 4, 5, 7, 9, 11]
KEY_PC = {
    "C": 0, "G": 7, "D": 2, "A": 9, "E": 4, "B": 11, "F": 5,
    "F#": 6, "A#": 10, "D#": 3, "G#": 8, "C#": 1,
}
KEY_PREF = ["C", "G", "D", "A", "E", "F", "B", "F#", "A#", "D#", "G#", "C#"]
# Chromatic offset within the major scale -> (digit, accidental).
CHROMATIC = {
    0: (1, ""), 1: (1, "#"), 2: (2, ""), 3: (3, "b"),
    4: (3, ""), 5: (4, ""), 6: (4, "#"), 7: (5, ""),
    8: (5, "#"), 9: (6, ""), 10: (7, "b"), 11: (7, ""),
}


def midi_to_jianpu(pitch, key_name):
    tonic = KEY_PC[key_name]
    base = 60 + ((tonic - 60) % 12)  # `1=` base register (C4..B4) from midi_data.ahk
    rel = pitch - base
    octave = rel // 12
    within = rel % 12
    digit, acc = CHROMATIC[within]
    prefix = "+" * octave if octave > 0 else "-" * (-octave)
    return f"{prefix}{digit}{acc}"


def meter_map(tracks, division, start_beat=None):
    """以 1/16 拍为单位，截取片段时继承片段起点之前的拍号。"""
    meters = {0: (4, 4)}
    changes = sorted((ev for tr in tracks for ev in tr if ev[0] == "meter"),
                     key=lambda ev: ev[1])
    for _, tick, meter in changes:
        at = round((tick / division - (start_beat or 0)) * 16)
        meters[max(0, at)] = meter
    return meters


# 5/16 拍保留为单个复合音值，避免旧版播放器在小节内重新起音。
DUR_TABLE = {
    64: "---", 48: "--", 32: "-", 28: "..", 24: ".", 16: "",
    15: "/...", 14: "/..", 12: "/.", 8: "/", 7: "//..", 6: "//.", 5: "//-////",
    4: "//", 3: "///.", 2: "///", 1: "////",
}


def choose_key(notes):
    """Pick the major key with the least out-of-scale weight."""
    weights = defaultdict(int)
    for on, dur, pitch in notes:
        weights[pitch % 12] += max(1, dur)
    best_key, best_score = "C", None
    for key in KEY_PREF:
        tonic = KEY_PC[key]
        scale = {(tonic + s) % 12 for s in MAJOR_SCALE}
        outside = sum(w for pc, w in weights.items() if pc not in scale)
        score = (outside, KEY_PREF.index(key))
        if best_score is None or score < best_score:
            best_score = score
            best_key = key
    return best_key


# ---------------------------------------------------------------------------
# MIDI -> score groups
# ---------------------------------------------------------------------------

def build_groups(notes, grid, mode):
    """Group notes by quantised onset.

    Returns list of (start_beats, dur_beats, [pitches]); durations never
    overlap the next onset (jianpu is a sequential format).
    """
    by_start = {}
    for on, dur, pitch in notes:
        start = round(on * grid) / grid
        end = round((on + dur) * grid) / grid
        if end <= start:
            end = start + 1.0 / grid
        g = by_start.setdefault(start, {"end": end, "pitches": set()})
        g["end"] = max(g["end"], end)
        g["pitches"].add(pitch)
    starts = sorted(by_start)
    groups = []
    for i, start in enumerate(starts):
        g = by_start[start]
        pitches = sorted(g["pitches"], reverse=(mode == "melody"))
        if mode == "melody":
            pitches = pitches[:1]
        end = g["end"]
        if i + 1 < len(starts):
            end = min(end, starts[i + 1])
        dur = round((end - start) * grid) / grid
        if dur < 1.0 / grid:
            dur = 1.0 / grid
        groups.append((start, dur, sorted(pitches)))
    return groups


def render(groups, key, bpm, title, source, license_note, meters=None):
    lines = [f"# {title}"]
    if source:
        lines.append(f"# 来源：{source}")
    if license_note:
        lines.append(f"# 许可：{license_note}")
    lines.append("# 由 midi_to_jianpu.py 自动转换")
    lines.append("1=B5" if key == "B" else f"1={key}")
    lines.append(f"bpm={bpm}")
    meters = meters or {0: (4, 4)}
    changes = iter(sorted(meters))
    change = next(changes)
    cursor = bar_end = bars = 0
    bar_length = 64
    row = []

    def flush():
        if row:
            lines.append(" ".join(row))
            row.clear()

    def emit_until(end, pitches):
        nonlocal cursor, change, bar_end, bar_length, bars
        tied = False
        while cursor < end:
            if cursor == change or cursor == bar_end:
                if cursor:
                    row.append("|")
                    bars += 1
                    if bars % 4 == 0:
                        flush()
                if cursor == change:
                    flush()
                    n, d = meters[cursor]
                    lines.append(f"meter={n}/{d}")
                    bar_length = 64 * n // d
                    change = next(changes, float("inf"))
                bar_end = cursor + bar_length
            remaining = min(end, bar_end, change) - cursor
            chunk = next(k for k in DUR_TABLE if k <= remaining)
            if not pitches:
                token = "-------1"
            else:
                prefix = "& " if tied else ""
                token = " ".join(prefix + midi_to_jianpu(p, key) for p in pitches)
                if len(pitches) > 1:
                    token = f"( {token} )"
            row.append(token + DUR_TABLE[chunk])
            cursor += chunk
            tied = True

    for start, dur, pitches in groups:
        emit_until(round(start * 16), [])
        emit_until(round((start + dur) * 16), pitches)
    if row:
        row.append("|")
    flush()
    return "\n".join(lines) + "\n"


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------

def convert(args):
    division, tracks = parse_midi(args.input)
    all_notes = [track_notes(t, division) for t in tracks]
    info = []
    for ti, notes in enumerate(all_notes):
        if notes:
            pitches = [n[2] for n in notes]
            info.append(f"track{ti}: {len(notes)} notes ({min(pitches)}..{max(pitches)})")
    print("MIDI:", "; ".join(info), file=sys.stderr)

    # Tracks with notes, in order; Mutopia piano MIDIs use track 0 = control.
    melodic = [ti for ti, ns in enumerate(all_notes) if ns]
    if args.tracks:
        sel = []
        for raw in args.tracks.split(","):
            raw = raw.strip()
            if not raw:
                continue
            ti = int(raw)
            if 0 <= ti < len(all_notes) and ti not in sel:
                sel.append(ti)
        if not sel:
            raise SystemExit("no valid tracks in --tracks")
    elif args.track == "upper":
        sel = melodic[:1]
    elif args.track == "lower":
        sel = melodic[1:2] if len(melodic) > 1 else melodic[:1]
    elif args.track == "both":
        sel = melodic[:2]
    else:
        sel = melodic
    print("selected tracks:", sel, file=sys.stderr)

    notes = []
    for ti in sel:
        for on, dur, pitch in all_notes[ti]:
            if args.start_beat is not None and on < args.start_beat - 1e-9:
                continue
            if args.end_beat is not None and on >= args.end_beat - 1e-9:
                continue
            notes.append((on, dur, pitch))
    if not notes:
        raise SystemExit("no notes selected")
    if args.start_beat is not None:
        base = args.start_beat
        notes = [(on - base, dur, pitch) for on, dur, pitch in notes]

    # Octave shift: keep as many notes as possible inside the 36-key range 48..83
    # (C3..B5), then fold any remaining out-of-range note by whole octaves.
    if args.transpose is not None:
        shift = args.transpose
    else:
        best = None
        for s in range(-args.max_shift * 12, args.max_shift * 12 + 1, 12):
            inside = sum(1 for _, _, p in notes if 48 <= p + s <= 83)
            score = (-inside, abs(s), -s)
            if best is None or score < best[0]:
                best = (score, s)
        shift = best[1]
    shifted = []
    dropped = 0
    folded = 0
    for on, dur, pitch in notes:
        p = pitch + shift
        if args.fold:
            while p < 48:
                p += 12
                folded += 1
            while p > 83:
                p -= 12
                folded += 1
        if 48 <= p <= 83:
            shifted.append((on, dur, p))
        else:
            dropped += 1
    print(
        f"octave shift: {shift:+d} semitones; notes kept {len(shifted)}/{len(notes)}, "
        f"dropped {dropped}, octave-folded {folded}",
        file=sys.stderr,
    )

    bpm = args.bpm if args.bpm is not None else midi_bpm(tracks)
    if not (30 < bpm < 600):
        bpm = 120
    bpm = round(bpm)
    key = args.key if args.key else choose_key(shifted)
    if key not in KEY_PC:
        raise SystemExit(f"unsupported key: {key}")
    grid = args.grid
    groups = build_groups(shifted, grid, args.mode)
    text = render(groups, key, bpm, args.title, args.source, args.license,
                  meter_map(tracks, division, args.start_beat))
    with open(args.output, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    pitches = [p for _, _, p in shifted]
    print(
        f"wrote {args.output}: key=1={key} bpm={bpm} octave-shift={shift:+d}",
        file=sys.stderr,
    )
    print(
        f"  notes={len(shifted)} choruses/onsets={len(groups)} dropped={dropped} "
        f"range={min(pitches)}..{max(pitches)} grid=1/{grid} beat mode={args.mode}",
        file=sys.stderr,
    )


def inspect_midi(path):
    division, tracks = parse_midi(path)
    notes = [n for ns in (track_notes(t, division) for t in tracks) for n in ns]
    print(f"=== {path} ===")
    print("division:", division, "tracks:", len(tracks), "notes:", len(notes),
          "bpm:", midi_bpm(tracks))
    for ti, tr in enumerate(tracks):
        ns = track_notes(tr, division)
        if ns:
            print(f" track {ti}: {len(ns)} notes range {min(n[2] for n in ns)}..{max(n[2] for n in ns)}")
    pitches = [n[2] for n in notes]
    print("pitches:", min(pitches), "..", max(pitches),
          "chromatic:", sorted(set(p % 12 for p in pitches)))
    print()


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("input", nargs="?")
    ap.add_argument("output", nargs="?")
    ap.add_argument("--inspect", action="store_true")
    ap.add_argument("--title", default="未命名")
    ap.add_argument("--source", default="")
    ap.add_argument("--license", default="")
    ap.add_argument("--track", choices=["upper", "lower", "both", "all"], default="upper")
    ap.add_argument("--tracks", default=None,
                    help="comma-separated original MIDI track indices to select (overrides --track)")
    ap.add_argument("--mode", choices=["block", "melody"], default="block")
    ap.add_argument("--start-beat", type=float, default=None)
    ap.add_argument("--end-beat", type=float, default=None)
    ap.add_argument("--transpose", type=int, default=None, help="octave shift in semitones")
    ap.add_argument("--max-shift", type=int, default=2, help="max whole-octave auto shift")
    ap.add_argument("--no-fold", dest="fold", action="store_false", help="drop notes outside 48..83 instead of folding by octaves")
    ap.set_defaults(fold=True)
    ap.add_argument("--key", default=None)
    ap.add_argument("--bpm", type=float, default=None)
    ap.add_argument("--grid", type=int, default=16)
    args = ap.parse_args()
    if args.inspect:
        for p in [args.input] + ([args.output] if args.output else []):
            if p:
                inspect_midi(p)
    else:
        if not args.input or not args.output:
            ap.error("input and output are required")
        convert(args)