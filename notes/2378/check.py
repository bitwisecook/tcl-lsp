#!/usr/bin/env python3
"""Exercise BPF007 against an already-built bpf-tcl; no compilation here."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import sys

parser = argparse.ArgumentParser()
parser.add_argument('binary', type=Path)
args = parser.parse_args()
binary = args.binary.resolve(strict=True)
root = Path(__file__).resolve().parent
message = 'loops are not supported yet — rewrite the handler without `while`/`for` (bounded loops are a follow-on)'
checks = [('while', 'while'), ('multiple', 'while'), ('reverse', 'for'), ('nested', 'while')]
receipts = []
for name, first in checks:
    source = root / f'{name}.bpftcl'
    lines = source.read_text().splitlines()
    line = next(i for i, text in enumerate(lines, 1) if re.match(r'^\s*(while|for)\s', text))
    assert lines[line - 1].lstrip().startswith(first + ' '), (name, lines[line - 1])
    run = subprocess.run([str(binary), 'check', str(source)], capture_output=True, text=True, check=False)
    expected = f'{source}:{line}:1: error[BPF007]: {message}\n'
    receipts.append({'case': name, 'exit': run.returncode, 'stdout': run.stdout, 'stderr': run.stderr, 'expected_stderr': expected})
    if run.returncode != 1 or run.stdout != '' or run.stderr != expected:
        print(json.dumps(receipts, indent=2), file=sys.stderr)
        raise SystemExit(f'{name}: unexpected diagnostic or position')
source = root / 'clean.bpftcl'
run = subprocess.run([str(binary), 'check', str(source)], capture_output=True, text=True, check=False)
receipts.append({'case': 'clean', 'exit': run.returncode, 'stdout': run.stdout, 'stderr': run.stderr})
if run.returncode != 0 or run.stderr != '' or not run.stdout.startswith('ok: 1 program(s)\n'):
    print(json.dumps(receipts, indent=2), file=sys.stderr)
    raise SystemExit('clean: unexpected result')
print(json.dumps({'binary': str(binary), 'cases': receipts}, indent=2))
