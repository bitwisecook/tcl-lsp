#!/usr/bin/env python3
"""Replay tcl-lsp fixtures: CLI diag vs settled LSP, hover/definition at a call, native tclsh."""
import os, argparse, json, shutil, subprocess, sys, tempfile
from pathlib import Path

ROOT = Path(os.environ.get("TCL_LSP_ROOT", "/home/user/tcl-lsp"))
TCL_BIN = os.environ["TCL_BIN"]
SERVER_BIN = os.environ["SERVER_BIN"]
PIN = Path.home()/".local/bin"
PROBE = ROOT / ".claude/skills/tcl-probe/tcl_probe.py"
PROFILES = ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"]
TCLSH = {v: PIN / f"tclsh{v.rsplit('.',1)[0]}" for v in ["8.4.20", "8.5.19", "8.6.18", "9.0.5", "9.1.0"]}


def probe(*args):
    extra = ["--tcl-bin", TCL_BIN] if args[0]=="diag" else ["--server-bin", SERVER_BIN]
    args = [a for a in args if a != "--require-fresh"]
    out = subprocess.run([sys.executable, str(PROBE), *args[:1], *extra, *args[1:]], capture_output=True, text=True)
    if out.returncode not in (0, 1):
        raise SystemExit(f"probe failed {args}: {out.stderr}")
    return json.loads(out.stdout) if out.stdout.strip() else None


def rows(payload):
    if isinstance(payload, dict) and isinstance(payload.get("result"), dict):
        payload = payload["result"]
    found = payload.get("diagnostics", [])
    res = []
    for d in (d for d in found if d.get("code")):
        res.append([d["code"], d["line0"], d["col0"]])
    return sorted(res, key=lambda r: (r[1] if r[1] is not None else -1, r[2] if r[2] is not None else -1, r[0]))


def run_case(fixture: Path, profile: str, at: str | None, nth: int):
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        target = work / fixture.name
        shutil.copy(fixture, target)
        (work / ".tcl-lsp.ini").write_text(f"[project]\ndialect = {profile}\n")
        cli = probe("diag", str(target), "--json", "--require-fresh", "--show-suppressed", "--dialect", profile)
        lsp = probe("lsp", "diagnostics", str(target), "--json", "--require-fresh", "--settle")
        row = {"case": fixture.stem, "profile": profile, "cli": rows(cli), "lsp": rows(lsp)}
        if at:
            for kind in ("hover", "definition"):
                row[kind] = probe("lsp", kind, str(target), "--json", "--require-fresh", "--at", at, "--nth", str(nth), "--offset", "1")
        return row


def native(fixture: Path):
    res = {}
    for v, tclsh in TCLSH.items():
        p = subprocess.run([str(tclsh), str(fixture)], capture_output=True, text=True, timeout=30)
        res[v] = {"rc": p.returncode, "stdout": p.stdout, "stderr": p.stderr}
    return res


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("fixtures", nargs="+", type=Path)
    ap.add_argument("--at")
    ap.add_argument("--nth", type=int, default=1)
    ap.add_argument("--out", type=Path, required=True)
    ns = ap.parse_args()
    result = []
    for fx in ns.fixtures:
        for prof in PROFILES:
            r = run_case(fx, prof, ns.at, ns.nth)
            r["agree"] = r["cli"] == r["lsp"]
            result.append(r)
            print(fx.stem, prof, "agree" if r["agree"] else "DIFFER", r["cli"], "" if r["agree"] else r["lsp"])
        result.append({"case": fx.stem, "native": native(fx)})
    ns.out.write_text(json.dumps(result, indent=1))


if __name__ == "__main__":
    main()
