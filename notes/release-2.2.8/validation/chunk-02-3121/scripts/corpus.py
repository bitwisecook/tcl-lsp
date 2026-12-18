#!/usr/bin/env python3
"""corpus.py BIN_NAME LISTFILE [DIALECT] [TAG]: batched `tcl diag --json` (chunks of 40 files; a debug-build process costs ~3.5 s CPU
to start, so per-file processes are ~15x slower), W210 only. Resumable. Writes results/corpus<TAG>-<BIN>.json =
{file: {'w210': [[line,col,msg]], 'chunk_wall': secs, 'chunk': i}}"""
import json, subprocess, sys, time
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
root = Path(__file__).resolve().parent.parent
BINS = {'fixed': '/home/user/rc2/target/debug/tcl', 'base': '/home/user/rc/target/debug/tcl',
        'base0': '/tmp/claude-0/s/252694261972/scratchpad/keep/base0/tcl'}
b, lst = sys.argv[1:3]; dialect = sys.argv[3] if len(sys.argv) > 3 else 'tcl8.6'; tag = sys.argv[4] if len(sys.argv) > 4 else ''
files = [l.strip() for l in open(lst) if l.strip()]
N = 10
chunks = [files[i:i + N] for i in range(0, len(files), N)]
op = root / 'results' / f'corpus{tag}-{b}.json'
out = json.load(open(op)) if op.exists() else {}
def one(ic):
    i, ch = ic
    for attempt in range(4):
        t = time.perf_counter()
        p = subprocess.run([BINS[b], 'diag', '--dialect', dialect, '--json'] + ch, capture_output=True, timeout=7200)
        dt = time.perf_counter() - t
        if p.returncode in (0, 1):
            try:
                d = json.loads(p.stdout)
                if len(d) == len(ch):
                    return i, {e['file']: {'w210': [[x['line'], x['column'], x['message']] for x in e['diagnostics'] if x['code'] == 'W210'],
                                           'chunk_wall': round(dt, 1), 'chunk': i} for e in d}
            except Exception:
                pass
        print('RETRY', b, i, p.returncode, flush=True)
    return i, None
todo = [(i, c) for i, c in enumerate(chunks) if not all(f in out for f in c)]
with ThreadPoolExecutor(int(__import__("os").environ.get("WORKERS", "2"))) as ex:
    for i, r in ex.map(one, todo):
        if r is None:
            print('FAILED chunk', i, flush=True); continue
        out.update(r); op.write_text(json.dumps(out, indent=0, sort_keys=True)); print(b, 'chunk', i, 'done', len(out), flush=True)
print('DONE', b, len(out), sum(len(v['w210']) for v in out.values()))
