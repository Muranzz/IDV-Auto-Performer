#!/usr/bin/env python3
"""Differential test: Rust `Domiso-Genshin.exe --dump` vs reference_parser.py.

Usage:
  python tools/difftest.py [--exe target/debug/Domiso-Genshin.exe] [--fuzz 300]

Compares parsed output for every bundled sheet plus randomly generated
sheets (commands, notes, chords, multiplets, arpeggios, rollback).
"""
import glob
import json
import os
import random
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)
import reference_parser as ref  # noqa: E402

NOTE_DATA = ref.load_note_data(os.path.join(ROOT, 'assets', 'data', 'midi_data.ahk'))


def run_rust(exe, content):
    with tempfile.TemporaryDirectory() as td:
        inp = os.path.join(td, 'sheet.txt')
        out = os.path.join(td, 'out.json')
        with open(inp, 'w', encoding='utf-8') as f:
            f.write(content)
        subprocess.run([exe, '--dump', inp, out], check=True)
        with open(out, encoding='utf-8') as f:
            return json.load(f)


def compare(rust, py):
    errors = []
    if abs(rust['beats'] - py['beats']) > 1e-6:
        errors.append(f"beats rust={rust['beats']} py={py['beats']}")
    if rust['note_count'] != py['note_count']:
        errors.append(f"note_count rust={rust['note_count']} py={py['note_count']}")
    if rust['genshin_fit_count'] != py['genshin_fit_count']:
        errors.append(f"fit rust={rust['genshin_fit_count']} py={py['genshin_fit_count']}")
    if rust['genshin'] != py['genshin']:
        for i, (a, b) in enumerate(zip(rust['genshin'], py['genshin'])):
            if a != b:
                errors.append(f"genshin[{i}] rust={a} py={b}")
                break
        if len(rust['genshin']) != len(py['genshin']):
            errors.append(f"genshin len rust={len(rust['genshin'])} py={len(py['genshin'])}")
    if rust['midi'] != py['midi']:
        keys = sorted(set(rust['midi']) | set(py['midi']), key=int)
        for k in keys:
            a, b = rust['midi'].get(k), py['midi'].get(k)
            if a != b:
                errors.append(f"midi[{k}] rust={a} py={b}")
                break
    return errors


def gen_sheet(rng):
    keys = ['1=C', '1=F#', '1=G', '1=D5', '1=F5#', '1=bb', 'bpm=120', 'bpm=96', 'bpm=85',
            'rollback=1', 'rollback=2.5', 'rollback=999', 'bpm=20', 'bpm=600']
    lines = []
    for _ in range(rng.randint(1, 8)):
        toks = []
        for _ in range(rng.randint(0, 10)):
            r = rng.random()
            if r < 0.12:
                toks.append(rng.choice(keys))
            elif r < 0.25:
                # chord
                inner = []
                for _ in range(rng.randint(1, 4)):
                    inner.append(rand_note(rng, allow_arp=False))
                toks.append('(')
                toks.extend(inner)
                toks.append(')' + rng.choice(['', '/', '--', '..', '/-']))
            elif r < 0.33:
                inner = [rand_note(rng, allow_arp=False) for _ in range(rng.randint(1, 5))]
                toks.append('{')
                toks.extend(inner)
                toks.append('}' + rng.choice(['', '/', '--', '.']))
            else:
                toks.append(rand_note(rng, allow_arp=True))
        lines.append(' '.join(toks))
    return '\n'.join(lines)


def rand_note(rng, allow_arp=True):
    s = ''
    if allow_arp and rng.random() < 0.15:
        s += '~'
    r = rng.random()
    if r < 0.25:
        s += '-' * rng.randint(1, 2)
    elif r < 0.5:
        s += '+' * rng.randint(1, 2)
    s += str(rng.randint(0, 7))
    if rng.random() < 0.25:
        s += rng.choice(['#', 'b', 'B'])
    s += ''.join(rng.choice('/-.') for _ in range(rng.randint(0, 4)))
    return s


def main():
    exe = os.path.join(ROOT, 'target', 'debug', 'Domiso-Genshin.exe')
    fuzz = 300
    args = sys.argv[1:]
    i = 0
    while i < len(args):
        if args[i] == '--exe':
            exe = args[i + 1]
            i += 2
        elif args[i] == '--fuzz':
            fuzz = int(args[i + 1])
            i += 2
        else:
            i += 1

    failures = 0
    checked = 0
    files = []
    for pattern in ('assets/example_sheets/*.txt', 'assets/example_sheets/unfinished/*.txt',
                    'assets/free_sheets/*.txt'):
        files.extend(sorted(glob.glob(os.path.join(ROOT, pattern))))

    for path in files:
        content = open(path, encoding='utf-8', errors='replace').read()
        if '======' in content:
            lines = content.replace('\r', '').split('\n')
            idx = next(i for i, l in enumerate(lines) if '======' in l)
            pcontent = '\n'.join(lines[idx + 1:]) + '\r\n'
        else:
            pcontent = content
        py = ref.parse(pcontent, NOTE_DATA)
        rust = run_rust(exe, content)
        errs = compare(rust, py)
        checked += 1
        if errs:
            failures += 1
            print(f'FAIL {os.path.relpath(path, ROOT)}: {errs[:3]}')
        else:
            print(f'ok   {os.path.relpath(path, ROOT)}: beats={py["beats"]} notes={py["note_count"]} fit={py["genshin_fit_count"]}')

    rng = random.Random(20261224)
    skipped = 0
    for n in range(fuzz):
        sheet = gen_sheet(rng)
        try:
            py = ref.parse(sheet + '\r\n', NOTE_DATA)
        except RuntimeError:
            # Original NotePlayer.Delay throws "Invalid offset" and aborts the
            # whole parse (uncaught AHK exception). The Rust port tolerates it;
            # such sheets have no reference result to compare against.
            skipped += 1
            continue
        rust = run_rust(exe, sheet)
        errs = compare(rust, py)
        checked += 1
        if errs:
            failures += 1
            print(f'FAIL fuzz#{n}: {errs[:3]}')
            print('---- sheet ----')
            print(sheet)
            print('---------------')
            if failures > 10:
                break

    print(f'\n{checked} cases checked, {failures} failures, {skipped} skipped (invalid-offset sheets)')
    sys.exit(1 if failures else 0)


if __name__ == '__main__':
    main()