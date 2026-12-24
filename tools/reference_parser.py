#!/usr/bin/env python3
"""Independent reference implementation of the original AHK sheet parser.

This mirrors `DoMiSo.ahk` line by line (not the Rust port) and is used by
`tools/difftest.py` to differential-test `Domiso-Genshin.exe --dump`.
"""
import json
import re
import sys

GENSHIN_MAP = {
    48: 'z', 50: 'x', 52: 'c', 53: 'v', 55: 'b', 57: 'n', 59: 'm',
    60: 'a', 62: 's', 64: 'd', 65: 'f', 67: 'g', 69: 'h', 71: 'j',
    72: 'q', 74: 'w', 76: 'e', 77: 'r', 79: 't', 81: 'y', 83: 'u',
}
# AHK v1 array literal is 1-based: baseOffset[0] == "" -> 0 in arithmetic
BASE_OFFSET = [0, 0, 2, 4, 5, 7, 9, 11]


def load_note_data(path):
    text = open(path, encoding='utf-8').read()
    m = re.search(r'NoteData\s*=\s*\n?\(?\n(.*?)\n\)', text, re.S)
    return m.group(1) if m else text


def note_base(note_data, key):
    # Original: RegExMatch(NoteData, "(\d\d?\d?)\s" key "\s", q) — NO "i" option.
    if key == '':
        return None
    try:
        m = re.search(r'(\d\d?\d?)\s' + key + r'\s', note_data)
    except re.error:
        return None
    return int(m.group(1)) if m else None


class Notes:
    def __init__(self):
        self.offset = 0.0
        self.timeline = {}

    def instrument(self, sound):
        off = int(round(self.offset))
        self.timeline.setdefault(off, []).append(['Instrument', sound])

    def delay(self, length):
        if self.offset + length < 0:
            raise RuntimeError('Invalid offset')
        self.offset += length

    def note(self, index, length):
        off = int(round(self.offset))
        self.timeline.setdefault(off, []).append(['NoteOn', index, 50])
        end = int(round(self.offset + length))
        self.timeline.setdefault(end, []).append(['NoteOff', index, 50])


def parse(content, note_data, instrument=0):
    ns = Notes()
    ns.instrument(instrument)
    base = 60
    beat_time = round(60000 / 80, 2)
    total_beats = 0.0
    genshin = []
    genshin_delay = 0.0
    arpeggio_start = 0.0
    arpeggio_delay_set = 40.0
    arpeggio_delay = 0.0
    last_note_time = 0.0

    def extra_length(basetime, src):
        last_base = beat_time
        for m in re.finditer(r'(/+|-+|\.+)', src):
            s = m.group(0)
            if '/' in s:
                t = last_base / (2 ** len(s))
                basetime = basetime - last_base + t
                last_base = t
            elif '-' in s:
                basetime += beat_time * len(s)
                last_base = beat_time
            else:
                db = last_base
                for _ in range(len(s)):
                    db *= 0.5
                    basetime += db
        return basetime

    for raw_line in content.split('\n'):
        line = raw_line.strip(' \t\r')
        chord = 0
        chord_time = 0.0
        multiplet = 0
        chord_cache = []
        multiplet_cache = []
        this_chord_beats = 0.0

        m = re.search(r'bpm=(\d+)', line, re.I)
        if m:
            v = int(m.group(1))
            if 30 < v < 600:
                beat_time = round(60000 / v, 2)

        m = re.search(r'1=([A-G]\d?\d?\#?|b?)', line, re.I)
        if m:
            b = note_base(note_data, m.group(1))
            if b is not None:
                base = b

        m = re.search(r'rollback=(\d+\.?\d*)', line, re.I)
        if m:
            back = float(m.group(1)) * beat_time
            if back <= ns.offset:
                ns.delay(-back)
                genshin_delay -= back
            else:
                ns.offset = 0
                genshin_delay = 0

        def note_parser(tok, chord_state, chord_time, multiplet_state, genshin_delay,
                        arpeggio_delay, last_note_time, chord_cache, multiplet_cache,
                        total_beats):
            note_time = beat_time
            arpeggio = tok['arpeggio']
            offs = tok['offs']
            note_tune = base + BASE_OFFSET[tok['digit']] + offs * 12
            if tok['semitone']:
                note_tune += tok['semitone']
            note_time = extra_length(beat_time, tok['len'])
            this_note_beats = note_time / beat_time
            if chord_state == 1:
                if note_tune > 0:
                    chord_cache.append([note_tune, note_time])
                    chord_time = note_time if note_time > chord_time else chord_time
            elif multiplet_state == 1:
                multiplet_cache.append([note_tune, note_time])
            else:
                is_arpeggio = False
                if arpeggio:
                    if note_time <= arpeggio_delay + 20:
                        return chord_time, genshin_delay, arpeggio_delay, last_note_time, total_beats
                    is_arpeggio = True
                    ns.delay(-last_note_time)
                    ns.delay(arpeggio_delay_set)
                    genshin_delay += arpeggio_delay_set - last_note_time
                    arpeggio_delay += arpeggio_delay_set
                    note_time -= arpeggio_delay
                else:
                    arpeggio_delay = 0.0
                if note_tune > 0:
                    ns.note(note_tune, note_time)
                    ns.delay(note_time)
                    genshin.append([int(round(genshin_delay)), int(round(note_time)),
                                    GENSHIN_MAP.get(note_tune)])
                else:
                    ns.delay(note_time)
                genshin_delay += note_time
                if not is_arpeggio:
                    total_beats += this_note_beats
            last_note_time = note_time
            return chord_time, genshin_delay, arpeggio_delay, last_note_time, total_beats

        for tok in [t for t in re.split(r'[ \t]+', line) if t]:
            m = re.match(r'^(~)?(-*|\+*)([0-7])(#|b)?((?:/|-|\.)*)\s?$', tok, re.I)
            if m:
                scale = m.group(2)
                offs = -len(scale) if '-' in scale else len(scale)
                semi = m.group(4)
                semitone = 1 if semi == '#' else (-1 if semi else None)
                parsed_tok = {
                    'arpeggio': bool(m.group(1)), 'offs': offs,
                    'digit': int(m.group(3)), 'semitone': semitone, 'len': m.group(5),
                }
                chord_time, genshin_delay, arpeggio_delay, last_note_time, total_beats = note_parser(
                    parsed_tok, chord, chord_time, multiplet, genshin_delay,
                    arpeggio_delay, last_note_time, chord_cache, multiplet_cache, total_beats)

            m = re.search(r'(\(|\{)', tok)
            if m:
                if m.group(1) == '(' and chord == 0:
                    chord = 1
                    chord_cache = []
                    chord_time = 0
                    this_chord_beats = 0
                elif m.group(1) == '{' and multiplet == 0:
                    multiplet = 1
                    multiplet_cache = []

            m = re.search(r'(\)|\})((?:\/|-|\.)*)\s?$', tok)
            if m:
                if m.group(1) == ')' and chord == 1:
                    chord = 0
                    if m.group(2):
                        chord_time = extra_length(chord_time, m.group(2))
                    for c in chord_cache:
                        ns.note(c[0], chord_time)
                        genshin.append([int(round(genshin_delay)), int(round(chord_time)),
                                        GENSHIN_MAP.get(c[0])])
                    ns.delay(chord_time)
                    genshin_delay += chord_time
                    total_beats += chord_time / beat_time
                if m.group(1) == '}' and multiplet == 1:
                    multiplet = 0
                    mtime = beat_time
                    if m.group(2):
                        mtime = extra_length(mtime, m.group(2))
                    mlen = sum(c[1] for c in multiplet_cache)
                    mk = mtime / mlen if mlen else 0
                    for c in multiplet_cache:
                        dur = mk * c[1]
                        if c[0] > 0:
                            ns.note(c[0], dur)
                        ns.delay(dur)
                        genshin.append([int(round(genshin_delay)), int(round(dur)),
                                        GENSHIN_MAP.get(c[0]) if c[0] > 0 else None])
                        genshin_delay += dur
                    total_beats += mtime / beat_time

    note_count = 0
    fit = 0
    for off in sorted(ns.timeline):
        for ev in ns.timeline[off]:
            if ev[0] == 'NoteOn':
                note_count += 1
                if ev[1] in GENSHIN_MAP:
                    fit += 1

    return {
        'beats': total_beats,
        'note_count': note_count,
        'genshin_fit_count': fit,
        'genshin': genshin,
        'midi': {str(k): ns.timeline[k] for k in sorted(ns.timeline)},
    }


if __name__ == '__main__':
    note_data = load_note_data(sys.argv[1])
    content = open(sys.argv[2], encoding='utf-8', errors='replace').read()
    if '======' in content:
        lines = content.replace('\r', '').split('\n')
        idx = next(i for i, l in enumerate(lines) if '======' in l)
        content = '\n'.join(lines[idx + 1:]) + '\r\n'
    print(json.dumps(parse(content, note_data), ensure_ascii=False))