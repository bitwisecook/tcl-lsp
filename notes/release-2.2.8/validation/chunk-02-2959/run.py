#!/usr/bin/env python3
"""Independent validation of tcl-lsp PR #3066 (chunk 02: #2959/#2117/#2912/#2913/#2915), stdlib only.

Part 1 replays the PR's 20 recorded Tcltest cases x 5 dialects (CLI + settled LSP) against product.tsv.
Part 2 scores the adversarial fixtures in fx/ (gen.py) against pinned tclsh for fixed, baseline and older baseline.
Positions: CLI line:col are 1-based; LSP line:col are 0-based.  Writes results.json.
Usage: run.py [--no-lsp]
"""
import csv, datetime, hashlib, json, os, re, shutil, subprocess, sys
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
FX = os.path.join(HERE, "fx")
SCR = "/tmp/claude-0/s/252694261972/scratchpad/v3066"
PROBE = "/home/user/tcl-lsp/.claude/skills/tcl-probe/tcl_probe.py"
AUDIT = "/home/user/audit"
BASEDIR = AUDIT + "/notes/release-2.2.8/tcltest-baseline"
BIN = os.path.expanduser("~/.local/bin")
SP = "/tmp/claude-0/s/252694261972/scratchpad"
CLI = {
    "fixed": "/home/user/rc/target/debug/tcl",
    "base": SP + "/base-3066p1/target/debug/tcl",
    "pre3072": SP + "/tcl-pre3072",
}
LSPBIN = "/home/user/rc/target/debug/tcl-lsp-server"
VERS = ["8.4", "8.5", "8.6", "9.0", "9.1"]
LSP_VERS = ["8.6", "9.1"]
WORKERS = 8
NOLSP = "--no-lsp" in sys.argv
ONLY = [a.split("=", 1)[1] for a in sys.argv if a.startswith("--only=")]  # fixture-name prefixes; merge into results.json


def run(cmd, **kw):
    kw.setdefault("timeout", 300)
    return subprocess.run(cmd, capture_output=True, text=True, errors="replace", **kw)


def sha(p):
    return hashlib.sha256(open(p, "rb").read()).hexdigest()


def tclsh(ver, path, cwd):
    r = run([f"{BIN}/tclsh{ver}", path], cwd=cwd, stdin=subprocess.DEVNULL)
    return dict(status=r.returncode, out=r.stdout + r.stderr)


def msgname(m):
    mm = re.match(r"Variable '(.*)' is read before it is set", m or "")
    return mm.group(1) if mm else None


def base(n):
    return n.split("(")[0] if n else n


def cli_run(which, ver, path, cwd):
    r = run([CLI[which], "diag", "--json", "--show-suppressed", "--dialect", f"tcl{ver}", path], cwd=cwd)
    txt = r.stdout[r.stdout.index("["):]
    d = json.loads(txt)[0]
    w = [dict(line=x["line"], col=x["column"], name=msgname(x["message"]), msg=x["message"])
         for x in d["diagnostics"] if x["code"] == "W210"]
    sup = [x for x in d.get("suppressed", []) if x.get("code") == "W210" or "W210" in (x.get("codes") or [])]
    other = sorted({x["code"] for x in d["diagnostics"] if x["code"] != "W210"})
    return dict(w210=w, suppressed_w210=len(sup), other_codes=other, exit=r.returncode)


def lsp_run(ver, path, tag):
    wd = os.path.join(SCR, "lsp", f"{tag}_{ver}")
    shutil.rmtree(wd, ignore_errors=True)
    os.makedirs(wd)
    dst = os.path.join(wd, os.path.basename(path))
    shutil.copy(path, dst)
    r = run(["python3", PROBE, "lsp", "diagnostics", dst, "--settle", "--language-id", f"tcl{ver}",
             "--server-bin", LSPBIN, "--json"], cwd=wd)
    d = json.loads(r.stdout)
    w = [dict(line=x["line0"], col=x["col0"], name=msgname(x.get("message")), msg=x.get("message"))
         for x in d["result"]["diagnostics"] if x["code"] == "W210"]
    return dict(w210=w, publish=d["result"]["publish"])


def fmt(ws, off):
    ws = sorted(ws, key=lambda x: (x["line"], x["col"]))
    return ", ".join(f'{x["name"]} {x["line"]}:{x["col"]}' for x in ws) or "∅"


def binfo(p):
    st = os.stat(p)
    return dict(path=p, mtime_utc=datetime.datetime.fromtimestamp(st.st_mtime, datetime.timezone.utc).isoformat(), sha256=sha(p))


def iso(name, src, ext=None):
    d = os.path.join(SCR, "iso", name)
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    dst = os.path.join(d, os.path.basename(src))
    shutil.copy(src, dst)
    return dst, d


def part1(res):
    rows = list(csv.DictReader(open(BASEDIR + "/product/fixtures.tsv"), delimiter="\t"))
    exp = {(r["case"], r["dialect"]): r for r in csv.DictReader(open(BASEDIR + "/merged-e8bf0787/product.tsv"), delimiter="\t")}
    jobs = []
    for r in rows:
        src = os.path.join(AUDIT, r["path"])
        r["sha_ok"] = sha(src) == r["sha256"]
        r["iso"], r["dir"] = iso("p1_" + r["case"], src)
    with ThreadPoolExecutor(WORKERS) as ex:
        futs = {}
        for r in rows:
            for v in VERS:
                futs[(r["case"], v, "cli")] = ex.submit(cli_run, "fixed", v, r["iso"], r["dir"])
                futs[(r["case"], v, "base")] = ex.submit(cli_run, "base", v, r["iso"], r["dir"])
                futs[(r["case"], v, "tclsh")] = ex.submit(lambda v=v, r=r: tclsh(v, BASEDIR + "/run-2117.tcl", r["dir"]) if False else
                                                          dict(zip(("status", "out"), (lambda x: (x.returncode, x.stdout + x.stderr))(run([f"{BIN}/tclsh{v}", BASEDIR + "/run-2117.tcl", r["iso"]], cwd=r["dir"], stdin=subprocess.DEVNULL)))))
                if not NOLSP and v in VERS:
                    futs[(r["case"], v, "lsp")] = ex.submit(lsp_run, v, r["iso"], "p1_" + r["case"])
        out = {k: f.result() for k, f in futs.items()}
    cases = []
    for r in rows:
        for v in VERS:
            c = out[(r["case"], v, "cli")]
            b = out[(r["case"], v, "base")]
            t = out[(r["case"], v, "tclsh")]
            l = out.get((r["case"], v, "lsp"))
            e = exp[(r["case"], f"tcl{v}")]
            cli_s = fmt(c["w210"], 1)
            row = dict(case=r["case"], dialect=f"tcl{v}", fixture_sha_matches=r["sha_ok"], expected_cli_1based=e["cli_w210_1based"],
                       cli_fixed_1based=cli_s, cli_matches_receipt=cli_s == e["cli_w210_1based"],
                       cli_baseline_1based=fmt(b["w210"], 1), suppressed_w210_fixed=c["suppressed_w210"],
                       tclsh_cant_read=sorted(set(re.findall(r"can't read \"([^\"]*)\"", t["out"]))), tclsh_status=t["status"])
            if l:
                ls = fmt(l["w210"], 0)
                row.update(expected_lsp_0based=e["lsp_w210_0based"], lsp_fixed_0based=ls, lsp_matches_receipt=ls == e["lsp_w210_0based"],
                           lsp_publish=l["publish"],
                           cli_eq_lsp=sorted((x["line"] - 1, x["col"] - 1, x["name"]) for x in c["w210"]) == sorted((x["line"], x["col"], x["name"]) for x in l["w210"]))
            # warned names vs tclsh failures
            row["warned_names"] = sorted({x["name"] for x in c["w210"]})
            cases.append(row)
    res["part1"] = cases


def score(truth_E, warned, ind):
    if ind:
        return "IND"
    if truth_E:
        return "TP" if warned else "FN"
    return "FP" if warned else "TN"


def part2(res):
    man = json.load(open(os.path.join(FX, "manifest.json")))
    allman = man
    if ONLY:
        pref = tuple(ONLY[0].split(","))
        man = [m for m in man if m["name"].startswith(pref)]
        names = {m["name"] for m in man}
        res["part2"] = [x for x in res["part2"] if x["fixture"] not in names]
    for m in man:
        m["iso"], m["dir"] = iso(m["name"], os.path.join(FX, m["name"] + ".test"))
    with ThreadPoolExecutor(WORKERS) as ex:
        futs = {}
        for m in man:
            for v in VERS:
                futs[(m["name"], v, "tclsh")] = ex.submit(tclsh, v, m["iso"], m["dir"])
                for w in CLI:
                    futs[(m["name"], v, w)] = ex.submit(cli_run, w, v, m["iso"], m["dir"])
                if not NOLSP and v in LSP_VERS:
                    futs[(m["name"], v, "lsp")] = ex.submit(lsp_run, v, m["iso"], m["name"])
        out = {k: f.result() for k, f in futs.items()}
    rows = []
    gen_mismatch = []
    for m in man:
        for v in VERS:
            t = out[(m["name"], v, "tclsh")]
            for ti, tg in enumerate(m["targets"]):
                tn = tg.get("tname", tg["var"])
                if tg["mode"] == "nofail":
                    truthE = "FAILED" not in t["out"]
                else:
                    truthE = f"can't read \"{tn}\"" in t["out"]
                if truthE != (tg["intent"] == "E"):
                    gen_mismatch.append(dict(fixture=m["name"], version=v, target=tg["var"], intent=tg["intent"], tclsh_truth="E" if truthE else "ok"))
                row = dict(fixture=m["name"], group=m["group"], spelling=m["spelling"], version=v, target=tg["var"], target_idx=ti,
                           line1=tg["line"], col1=tg["col"], col1_bytes=tg["col_bytes"], scope=tg["scope"], ind_flag=tg["ind"],
                           intent=tg["intent"], truth="E" if truthE else "ok", tclsh_status=t["status"], note=m["note"])
                for w in list(CLI) + ["lsp"]:
                    o = out.get((m["name"], v, w))
                    if o is None:
                        continue
                    off = 0 if w == "lsp" else 1
                    hit = [x for x in o["w210"] if x["line"] == tg["line"] - 1 + off and base(x["name"]) == base(tg["var"])]
                    warned = bool(hit)
                    cls = score(truthE, warned, tg["ind"])
                    row[w] = dict(cls=cls, warned=warned, pos=[(x["line"], x["col"]) for x in hit])
                    if warned and truthE:
                        row[w]["anchor_ok"] = any(x["col"] == tg["col"] - 1 + off for x in hit)
                        row[w]["anchor_ok_bytes"] = any(x["col"] == tg["col_bytes"] - 1 + off for x in hit)
                rows.append(row)
            # stray warnings (no target on that line/name)
            for w in list(CLI) + ["lsp"]:
                o = out.get((m["name"], v, w))
                if o is None:
                    continue
                off = 0 if w == "lsp" else 1
                for x in o["w210"]:
                    if not any(x["line"] == tg["line"] - 1 + off and base(x["name"]) == base(tg["var"]) for tg in m["targets"]):
                        rows.append(dict(fixture=m["name"], group=m["group"], spelling=m["spelling"], version=v, stray=True, surface=w,
                                         target=x["name"], pos=(x["line"], x["col"]), msg=x["msg"], scope="in", cls="FP"))
            for w in CLI:
                sp = out[(m["name"], v, w)]["suppressed_w210"]
                if sp:
                    rows.append(dict(fixture=m["name"], version=v, suppressed_w210=sp, surface=w))
    if ONLY:
        names = {m["name"] for m in man}
        res["generator_vs_tclsh_mismatch"] = [x for x in res["generator_vs_tclsh_mismatch"] if x["fixture"] not in names]
    res["part2"] = res.get("part2", []) + rows
    res["generator_vs_tclsh_mismatch"] = res.get("generator_vs_tclsh_mismatch", []) + gen_mismatch
    res["fixture_count"] = len(allman)
    res["target_count"] = sum(len(m["targets"]) for m in allman)


def main():
    os.makedirs(SCR, exist_ok=True)
    res = dict(binaries={k: binfo(p) for k, p in CLI.items()})
    res["binaries"]["lsp_fixed"] = binfo(LSPBIN)
    res["rc_head"] = run(["git", "-C", "/home/user/rc", "rev-parse", "HEAD"]).stdout.strip()
    res["rc_status"] = run(["git", "-C", "/home/user/rc", "status", "--porcelain", "--untracked-files=no"]).stdout.strip()
    res["patchlevels"] = {v: subprocess.run([f"{BIN}/tclsh{v}"], input="puts [info patchlevel]", capture_output=True, text=True).stdout.strip() for v in VERS}
    if ONLY:
        res = json.load(open(os.path.join(HERE, "results.json")))
    else:
        part1(res)
        json.dump(res, open(os.path.join(HERE, "results.json"), "w"), indent=1, default=str)
        res["part2"] = []
    part2(res)
    json.dump(res, open(os.path.join(HERE, "results.json"), "w"), indent=1, default=str)
    print("done", len(res["part1"]), "part1 rows;", len(res["part2"]), "part2 rows")


if __name__ == "__main__":
    main()
