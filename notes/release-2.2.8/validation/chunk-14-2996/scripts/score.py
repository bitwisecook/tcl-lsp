#!/usr/bin/env python3
"""Phase B: split batch outputs per fixture, run under the pinned tclsh, score MATCH/MISMATCH."""
import os, sys, re, subprocess, glob, json, time
from concurrent.futures import ThreadPoolExecutor
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FX = sorted(glob.glob(ROOT + "/fixtures/fx_*.tcl"))
IDS = [int(re.search(r"fx_(\d+)", f).group(1)) for f in FX]
BOUNDS = [(1, 250), (251, 500), (501, 750), (751, 921), (922, 5000)]
DIAL = ["8.4", "8.5", "8.6", "9.0", "9.1"]
MODES = ["opt", "min", "minc"]
BINS = ["fixed", "base"]
RAW = ROOT + "/results/raw"; OUT = ROOT + "/results/out"
env = dict(os.environ, LC_ALL="C.UTF-8")
SENT = re.compile(r"@@FXEND_(\d+)@@")
home = os.path.expanduser("~/.local/bin")

def tcl(v, path):
    t0 = time.time()
    try:
        p = subprocess.run([f"{home}/tclsh{v}", path], capture_output=True, env=env, timeout=15, stdin=subprocess.DEVNULL, cwd=os.path.dirname(path))
        so = p.stdout.decode("utf-8", "replace"); se = p.stderr.decode("utf-8", "replace"); rc = p.returncode
    except subprocess.TimeoutExpired:
        so, se, rc = "", "", "TIMEOUT"
    se1 = se.split("\n")[0].replace(path, "F")
    return {"out": so, "err1": se1, "rc": rc, "t": round(time.time() - t0, 2)}

def split(raw):
    ms = list(SENT.finditer(raw)); res = {}; prev = 0
    for m in ms:
        end = m.end()
        res[int(m.group(1))] = raw[prev:end].lstrip(";\n ")
        # consume rest of the sentinel line / joining semicolon
        nxt = end
        while nxt < len(raw) and raw[nxt] in ";\n ": nxt += 1
        prev = nxt
    trailer = raw[prev:]
    codes = {}; cur = None
    for line in trailer.splitlines():
        mm = re.match(r"# file: .*fx_(\d+)\.tcl", line)
        if mm: cur = int(mm.group(1)); codes.setdefault(cur, []); continue
        mm = re.match(r"# (O\d{3})\b", line)
        if mm and cur is not None: codes[cur].append(mm.group(1))
    return res, codes

def main():
    os.makedirs(OUT, exist_ok=True)
    # originals
    jobs = [(i, v, f) for i, f in zip(IDS, FX) for v in DIAL]
    with ThreadPoolExecutor(6) as ex:
        orig = dict(((i, v), r) for (i, v, f), r in zip(jobs, ex.map(lambda j: tcl(j[1], j[2]), jobs)))
    # transformed texts
    texts = {}; codes = {}; missing = {}
    for b in BINS:
        for m in MODES:
            for d in DIAL:
                for bi, (lo, hi) in enumerate(BOUNDS):
                    base = f"{RAW}/{b}_{m}_{d}_b{bi}"
                    want = [i for i in IDS if lo <= i <= hi]
                    if not os.path.exists(base + ".out"):
                        for i in want: missing[(i, b, m, d)] = "NOBATCH"
                        continue
                    raw = open(base + ".out", encoding="utf-8", errors="replace").read()
                    res, cd = split(raw)
                    for i in want:
                        if i in res:
                            texts[(i, b, m, d)] = res[i]; codes[(i, b, m, d)] = cd.get(i, [])
                        else:
                            missing[(i, b, m, d)] = "NOSENTINEL"
    # write transformed files and run
    todo = []
    for (i, b, m, d), t in texts.items():
        p = f"{OUT}/{b}/{m}/{d}/fx_{i:04d}.tcl"
        os.makedirs(os.path.dirname(p), exist_ok=True)
        open(p, "w", encoding="utf-8").write(t if t.endswith("\n") else t + "\n")
        todo.append(((i, b, m, d), d, p))
    with ThreadPoolExecutor(6) as ex:
        runs = list(ex.map(lambda j: tcl(j[1], j[2]), todo))
    score = {}
    for ((key, d, p), r) in zip(todo, runs):
        o = orig[(key[0], d)]
        ok = (r["out"] == o["out"] and r["rc"] == o["rc"] and r["err1"].replace("F", "F") == o["err1"].replace(".tcl", ".tcl"))
        # err1 contains the path only when error mentions it; normalised to F already
        why = []
        if r["out"] != o["out"]: why.append("stdout")
        if r["rc"] != o["rc"]: why.append("exit")
        if r["err1"] != o["err1"]: why.append("stderr")
        score[key] = {"status": "MATCH" if not why else "MISMATCH", "why": why, "codes": codes[key], "t": r["t"],
                      "orig": {k: o[k] for k in ("out", "err1", "rc")}, "got": {k: r[k] for k in ("out", "err1", "rc")}}
    for key, why in missing.items():
        score[key] = {"status": "TOOLFAIL", "why": [why], "codes": [], "t": 0, "orig": None, "got": None}
    ser = {"|".join(map(str, k)): v for k, v in score.items()}
    json.dump(ser, open(ROOT + "/results/scores.json", "w"), ensure_ascii=False)
    json.dump({f"{i}|{v}": o for (i, v), o in orig.items()}, open(ROOT + "/results/orig.json", "w"), ensure_ascii=False)
    from collections import Counter
    c = Counter((k[1], k[2], v["status"]) for k, v in score.items())
    for k in sorted(c): print(k, c[k])
main()
