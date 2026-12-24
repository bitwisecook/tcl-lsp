"""dis.py <binary> <seed> <n> <dir>...: rewrite each program with random codes off, or noqa on
random lines, and compare it with the original. A failure that also happens with nothing off is skipped."""
import pathlib, random, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
binary, seed, n, dirs = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4:]
CODES = [f"O{c}" for c in range(100, 131)]
rng = random.Random(seed)
def sh(cmd, text=None):
    p = subprocess.run(cmd, input=text, capture_output=True, text=True, errors="replace", timeout=30)
    return p.returncode, p.stdout, p.stderr
def run(series, text):
    with tempfile.TemporaryDirectory() as t:
        f = pathlib.Path(t, "in.tcl"); f.write_text(text)
        c, o, e = sh([f"tclsh{series}", str(f)])
        return c, o, e.splitlines()[:1]
def opt(series, text, args):
    with tempfile.TemporaryDirectory() as t:
        f = pathlib.Path(t, "in.tcl"); f.write_text(text)
        return sh([binary, "opt", *args, "--dialect", f"tcl{series}", str(f)])[1]
def job(j):
    path, series, args, text = j
    try:
        want = run(series, text)
        if run(series, opt(series, text, args)) == want: return "ok", j
        full = opt(series, path.read_text(), ["--profile", "full"])
        return ("known" if run(series, full) != run(series, path.read_text()) else "BAD"), j
    except subprocess.TimeoutExpired: return "timeout", j
files = [p for d in dirs for p in sorted(pathlib.Path(d).glob("*.tcl"))]
jobs = []
for _ in range(n):
    p = rng.choice(files); text = p.read_text(); args = ["--profile", "full"]
    if rng.random() < .75:
        for c in rng.sample(CODES, rng.choice([1, 2, 4, 12])): args += ["--disable", c]
    else:
        lines = text.split("\n"); k = rng.randrange(len(lines))
        lines.insert(k, "# noqa: " + ",".join(rng.sample(CODES, 12))); text = "\n".join(lines)
    jobs.append((p, rng.choice(["8.4", "8.6", "9.0"]), args, text))
tally = {}
with ThreadPoolExecutor(3) as ex:
    for r, (p, s, a, t) in ex.map(job, jobs):
        tally[r] = tally.get(r, 0) + 1
        if r == "BAD": print(p.parent.name, p.name, s, " ".join(a[2:]) or "noqa:" + next(l for l in t.split("\n") if l.startswith("# noqa")))
print(tally)
