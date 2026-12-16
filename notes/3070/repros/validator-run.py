#!/usr/bin/env python3
"""Post-merge replay of PR #3048 (issue #2065, C243/C244) on a clean merged `rust` build.

Standard library only.  Usage:  python3 run.py [--jobs N]

Writes results.json next to this file.  Never modifies the worktree.
Positions: every stored position is [code, line0, col0], 0-based (the format of the
recorded pr3048-536b4367-*.json).  CLI JSON gives 1-based line1/col1; we use its
line0/col0 fields, which the probe derives from them.
"""
import argparse, json, os, re, subprocess, sys, shutil, tempfile, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path("/home/user/audit/notes/release-2.2.8/validation/chunk-01-2065")
RC = Path("/home/user/tcl-lsp")
TCL = RC / "target/debug/tcl"
SERVER = RC / "target/debug/tcl-lsp-server"
PROBE = Path("/home/user/tcl-lsp/.claude/skills/tcl-probe/tcl_probe.py")
REPROS = Path("/home/user/audit/notes/2065/repros")
REC_ORIG = REPROS / "pr3048-536b4367-cli-lsp.json"
REC_NS = REPROS / "pr3048-536b4367-namespace-controls.json"
CONTROLS = HERE / "controls"
SCRATCH = Path(os.environ.get("SCRATCH", "/tmp/v3070"))
TCLSH_DIR = Path("/home/user/tcl-lsp/tmp")
PROFILES = ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"]
TCLSH = {"8.4": "tcl8.4.20/unix/tclsh", "8.5": "tcl8.5.19/unix/tclsh", "8.6": "tcl8.6.18/unix/tclsh", "9.0": "tcl9.0.5/unix/tclsh", "9.1": "tcl9.1.0/unix/tclsh"}
ORIG = ["qualified-shadow", "qualified-global-shadow", "bare-shadow-control"]
NS = ["bare-alias-lifetime-control", "bare-alias-namespace-control", "original-shadows",
      "qualified-binary-shadow", "qualified-binding-lifetime", "qualified-command-move-control",
      "qualified-implicit-parent-control", "relative-qualified-control"]
EXTRA_FIXTURES = ["qualified-binding-lifetime"]  # all 11 fixtures run under tclsh
ALL_FIXTURES = sorted(p.stem for p in REPROS.glob("*.tcl"))
OWN = sorted(p.stem for p in CONTROLS.glob("own-*.tcl"))


def run(cmd, cwd=None, timeout=300):
    p = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, timeout=timeout)
    return p.returncode, p.stdout, p.stderr


def probe_json(args, cwd=None):
    rc, out, err = run([sys.executable, "-I", str(PROBE)] + args + ["--json"], cwd=cwd)
    try:
        return rc, json.loads(out), err
    except Exception:
        return rc, None, out + err


def stage(fixture_path: Path, tag: str) -> Path:
    d = SCRATCH / "work" / tag
    d.mkdir(parents=True, exist_ok=True)
    dst = d / fixture_path.name
    shutil.copyfile(fixture_path, dst)
    return dst


def norm(rows):
    return sorted([r[0], r[1], r[2]] for r in rows)


def cli_diag(fixture: Path, profile: str):
    # one workspace-free CLI run via the probe (fresh check on, suppressed shown)
    rc, j, err = probe_json(["diag", str(fixture), "--tcl-bin", str(TCL), "--dialect", profile,
                             "--require-fresh", "--show-suppressed"])
    if j is None:
        return {"error": err, "rc": rc}
    rows = [d for d in j["diagnostics"] if not d["suppressed"] and d["code"]]
    sup = [d["message"] + " [" + str(d["reason"]) + "]" for d in j["diagnostics"] if d["suppressed"]]
    return {"rc": rc, "run_exit": j["runs"][0]["exit_code"],
            "diags": norm([[d["code"], d["line0"], d["col0"]] for d in rows]),
            "messages": {f'{d["code"]}@{d["line0"]}:{d["col0"]}': d["message"] for d in rows},
            "suppressed_n": len(sup), "binary": j["binary"]}


def lsp_diag(fixture: Path, profile: str):
    rc, j, err = probe_json(["lsp", "diagnostics", fixture.name, "--settle", "--language-id", profile,
                             "--require-fresh", "--server-bin", str(SERVER)], cwd=str(fixture.parent))
    if j is None:
        return {"error": err, "rc": rc}
    r = j["result"]
    return {"rc": rc, "publish": r["publish"],
            "diags": norm([[d["code"], d["line0"], d["col0"]] for d in r["diagnostics"]]),
            "binary": j["binary"]}


def lsp_pos(op, fixture: Path, profile: str, needle: str, nth: int, offset: int):
    rc, j, err = probe_json(["lsp", op, fixture.name, "--at", needle, "--nth", str(nth), "--offset", str(offset),
                             "--language-id", profile, "--require-fresh", "--server-bin", str(SERVER)],
                            cwd=str(fixture.parent))
    if j is None:
        return {"error": err, "rc": rc}
    return {"rc": rc, "position": j["position"], "result": j["result"]}


def patchlevels():
    pl = {}
    for v, exe in TCLSH.items():
        p = subprocess.run([str(TCLSH_DIR / exe)], input="puts [info patchlevel]\n", capture_output=True, text=True)
        pl[v] = p.stdout.strip()
    return pl


def native_clean(fixture: Path):
    out = {}
    pls = patchlevels()
    for v, exe in TCLSH.items():
        rc, so, se = run([str(TCLSH_DIR / exe), str(fixture)], cwd=str(SCRATCH))
        out[pls[v]] = {"rc": rc, "stdout": so, "stderr": se}
    return out


def build_info():
    info = {}
    for name, p in (("tcl", TCL), ("tcl-lsp-server", SERVER)):
        if not p.exists():
            print(f"MISSING BINARY {p}", file=sys.stderr)
            sys.exit(3)
        st = p.stat()
        info[name] = {"path": str(p), "mtime_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(st.st_mtime)),
                      "mtime_epoch": st.st_mtime}
    info["tcl --version"] = run([str(TCL), "--version"])[1].strip()
    info["git_head"] = run(["git", "-C", str(RC), "rev-parse", "HEAD"])[1].strip()
    info["contains_2ae59130"] = run(["git", "-C", str(RC), "merge-base", "--is-ancestor", "2ae59130", "HEAD"])[0] == 0
    # staleness measured against the rc worktree itself (probe measures against its own checkout)
    newest = 0.0
    nf = ""
    for root in ("rust", "specs"):
        for dp, dn, fn in os.walk(RC / root):
            if "target" in dp.split(os.sep):
                continue
            for f in fn:
                try:
                    m = os.stat(os.path.join(dp, f)).st_mtime
                except OSError:
                    continue
                if m > newest:
                    newest, nf = m, os.path.join(dp, f)
    info["newest_rc_source"] = nf
    info["newest_rc_source_epoch"] = newest
    info["binaries_newer_than_rc_sources"] = min(info["tcl"]["mtime_epoch"], info["tcl-lsp-server"]["mtime_epoch"]) >= newest
    info["git_status_clean"] = run(["git", "-C", str(RC), "status", "--porcelain", "--untracked-files=no"])[1].strip() == ""
    return info


def pos_str(r):
    return f"{r[0]}@L{r[1]}:C{r[2]}(0-based)"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--jobs", type=int, default=6)
    args = ap.parse_args()
    shutil.rmtree(SCRATCH / "work", ignore_errors=True)
    (SCRATCH / "work").mkdir(parents=True, exist_ok=True)

    res = {"build": build_info(), "pins": patchlevels()}
    rec_o = json.load(open(REC_ORIG))
    rec_n = json.load(open(REC_NS))
    rec_native = {e["case"]: e["native"] for e in rec_o + rec_n if "native" in e}
    rec_cmp = {(e["case"], e["profile"]): e for e in rec_o + rec_n if "profile" in e}

    # 1. native ground truth, every fixture + own controls
    fixtures = {n: REPROS / f"{n}.tcl" for n in ALL_FIXTURES}
    for n in OWN:
        fixtures[n] = CONTROLS / f"{n}.tcl"
    res["native"] = {n: native_clean(p) for n, p in fixtures.items()}

    # 2. replay comparisons
    jobs = []
    for n in ORIG + NS:
        for pr in PROFILES:
            jobs.append((n, pr))
    staged = {n: stage(REPROS / f"{n}.tcl", f"{n}") for n in ORIG + NS}

    def work(job):
        n, pr = job
        f = staged[n]
        # separate dir per (case, profile) so LSP workspaces never overlap
        d = SCRATCH / "work" / f"{n}__{pr}"
        d.mkdir(parents=True, exist_ok=True)
        f2 = d / f.name
        shutil.copyfile(f, f2)
        out = {"case": n, "profile": pr, "cli": cli_diag(f2, pr), "lsp": lsp_diag(f2, pr)}
        rec = rec_cmp[(n, pr)]
        if n in ORIG:
            hp = rec["hover"]["position"]
            args_ = (f2, pr, hp["needle"], hp["nth"], hp["offset"])
            out["hover"] = lsp_pos("hover", *args_)
            out["definition"] = lsp_pos("definition", *args_)
        return out

    with ThreadPoolExecutor(args.jobs) as ex:
        replay = list(ex.map(work, jobs))

    cmp_rows = []
    mismatches = []

    def mm(case, profile, what, recorded, observed, note=""):
        mismatches.append({"case": case, "profile": profile, "what": what, "recorded": recorded,
                           "observed": observed, "note": note})

    for o in replay:
        n, pr = o["case"], o["profile"]
        rec = rec_cmp[(n, pr)]
        row = {"case": n, "profile": pr, "set": "original" if n in ORIG else "namespace-control"}
        for side in ("cli", "lsp"):
            if "error" in o[side]:
                mm(n, pr, side + " probe error", None, o[side]["error"][:300]); row[side] = "ERROR"; continue
            ok = o[side]["diags"] == norm(rec[side])
            row[side] = "same" if ok else "DIFF"
            row[side + "_diags"] = o[side]["diags"]
            if not ok:
                mm(n, pr, side + " diagnostics [code,line0,col0]", norm(rec[side]), o[side]["diags"])
        if "diags" in o["cli"] and "diags" in o["lsp"]:
            row["cli_eq_lsp"] = o["cli"]["diags"] == o["lsp"]["diags"]
            row["recorded_cli_eq_lsp"] = norm(rec["cli"]) == norm(rec["lsp"])
        if n in ORIG:
            for k in ("hover", "definition"):
                ro = rec[k]["result"]
                ob = o[k].get("result")
                if k == "hover":
                    same = ob is not None and ob.get("contents") == ro.get("contents") and ob.get("status") == ro.get("status")
                else:
                    same = ob is not None and ob.get("locations") == ro.get("locations")
                row[k] = "same" if same else "DIFF"
                row[k + "_position_line0_col0"] = [o[k].get("position", {}).get("line0"), o[k].get("position", {}).get("col0")] if "position" in o[k] else None
                row[k + "_observed"] = ob
                if not same:
                    mm(n, pr, k, ro, ob)
        cmp_rows.append(row)
    res["replay"] = cmp_rows

    # native diff vs recorded
    nat_rows = []
    for n in ORIG + NS:
        recn = rec_native[n]
        obs = {pl: r for pl, r in res["native"][n].items()}
        for pl, r in obs.items():
            # recorded keyed by same patchlevel strings
            rr = recn.get(pl)
            same = rr == r
            nat_rows.append({"case": n, "tclsh": pl, "same_as_recorded": same, "observed": r, "recorded": rr})
            if not same:
                mm(n, pl, "tclsh output", rr, r)
    res["native_vs_recorded"] = nat_rows

    # README-derived extra checks (not in the recorded JSON): alias lifetime hover/definition
    extra = []
    f = staged["bare-alias-lifetime-control"]
    for pr in PROFILES:
        d = SCRATCH / "work" / f"alias-hover__{pr}"
        d.mkdir(parents=True, exist_ok=True)
        f2 = d / f.name
        shutil.copyfile(f, f2)
        # local call is the first `format` call: `puts [format %b 1]` (line0 3) -- 3rd "format" occurrence
        h = lsp_pos("hover", f2, pr, "format", 3, 1)
        de = lsp_pos("definition", f2, pr, "format", 3, 1)
        g = lsp_pos("hover", f2, pr, "format %b 2", 1, 1)
        extra.append({"profile": pr, "local_call_hover": h.get("result"), "local_call_definition": de.get("result"),
                      "global_call_hover": g.get("result"), "pos_local": h.get("position"), "pos_global": g.get("position")})
        hc = (h.get("result") or {}).get("contents", "")
        dl = (de.get("result") or {}).get("locations", [])
        if "::list" in hc or "Alias" in hc:
            mm("bare-alias-lifetime-control", pr, "README: hover on local `format %b 1` call must not show the global alias",
               "local proc", hc)
        if not (dl and dl[0]["line0"] == 1 and dl[0]["col0"] == 9):
            mm("bare-alias-lifetime-control", pr, "README: definition of local call should be LSP 1:9 (0-based)",
               {"line0": 1, "col0": 9}, dl)
        if "::list" not in (g.get("result") or {}).get("contents", ""):
            mm("bare-alias-lifetime-control", pr, "README: global call must still show the ::list alias", "Alias -> ::list",
               (g.get("result") or {}).get("contents"))
    res["readme_alias_hover_checks"] = extra

    # 3. own controls: expected W138 lines = lines tagged ';# BUILTIN' on 8.4/8.5; none on 8.6+
    own_rows = []
    own_jobs = [(n, pr) for n in OWN for pr in PROFILES]
    own_stage = {n: stage(CONTROLS / f"{n}.tcl", f"own-{n}") for n in OWN}

    def own_work(job):
        n, pr = job
        d = SCRATCH / "work" / f"own-{n}__{pr}"
        d.mkdir(parents=True, exist_ok=True)
        f2 = d / own_stage[n].name
        shutil.copyfile(own_stage[n], f2)
        return {"case": n, "profile": pr, "cli": cli_diag(f2, pr), "lsp": lsp_diag(f2, pr)}

    with ThreadPoolExecutor(args.jobs) as ex:
        own_res = list(ex.map(own_work, own_jobs))
    own_findings = []
    for o in own_res:
        n, pr = o["case"], o["profile"]
        src = (CONTROLS / f"{n}.tcl").read_text().splitlines()
        builtin_lines = [i for i, l in enumerate(src) if ";# BUILTIN" in l]
        w138_expect = builtin_lines if pr in ("tcl8.4", "tcl8.5") else []
        row = {"case": n, "profile": pr, "expected_W138_line0": w138_expect}
        for side in ("cli", "lsp"):
            if "error" in o[side]:
                row[side] = "ERROR"; own_findings.append({"case": n, "profile": pr, "side": side, "kind": "probe error", "detail": o[side]["error"][:300]}); continue
            got = sorted({d[1] for d in o[side]["diags"] if d[0] == "W138"})
            row[side + "_W138_line0"] = got
            row[side + "_all"] = o[side]["diags"]
            for ln in sorted(set(got) - set(w138_expect)):
                own_findings.append({"case": n, "profile": pr, "side": side, "kind": "FALSE_POSITIVE W138",
                                     "detail": f"line0 {ln} (1-based line {ln+1}): {src[ln].strip()}"})
            for ln in sorted(set(w138_expect) - set(got)):
                own_findings.append({"case": n, "profile": pr, "side": side, "kind": "FALSE_NEGATIVE W138",
                                     "detail": f"line0 {ln} (1-based line {ln+1}): {src[ln].strip()}"})
            # any other non-style diagnostic worth surfacing
            for d in o[side]["diags"]:
                if d[0] not in ("W138", "W302"):
                    row.setdefault("other_diags_" + side, []).append(d)
        if "diags" in o["cli"] and "diags" in o["lsp"]:
            row["cli_eq_lsp"] = o["cli"]["diags"] == o["lsp"]["diags"]
            if not row["cli_eq_lsp"]:
                own_findings.append({"case": n, "profile": pr, "side": "cli-vs-lsp", "kind": "CLI/LSP DISAGREE",
                                     "detail": f"cli={o['cli']['diags']} lsp={o['lsp']['diags']}"})
        own_rows.append(row)

    # hover/definition on own controls (local-call resolution), 8.4 and 9.1 only
    own_nav = []
    nav_specs = [
        ("own-nested-ns-qualified", "format %b 5", 1, 1, "::a::b::format"),
        ("own-rename-qualified", "format %b 5", 1, 1, "::n::format"),
        ("own-rename-qualified", "fmt2 %b 5", 1, 1, "fmt2"),
        ("own-qualified-in-own-ns", "format %b 5", 1, 1, "::n::format"),
        ("own-import-shadow", "format %b 5", 1, 1, "format"),
        ("own-alias-in-ns-qualified-target", "format %b 1", 1, 1, "::n::helper"),
        ("own-alias-in-ns-qualified-target", "format %b 2", 1, 1, "::n::helper"),
    ]

    def nav_work(spec):
        n, needle, nth, off, expect = spec
        out = []
        for pr in ("tcl8.4", "tcl9.1"):
            d = SCRATCH / "work" / f"nav-{n}-{abs(hash(needle))%1000}__{pr}"
            d.mkdir(parents=True, exist_ok=True)
            f2 = d / (n + ".tcl")
            shutil.copyfile(CONTROLS / f"{n}.tcl", f2)
            h = lsp_pos("hover", f2, pr, needle, nth, off)
            de = lsp_pos("definition", f2, pr, needle, nth, off)
            out.append({"case": n, "profile": pr, "needle": needle, "nth": nth, "offset": off, "expect_hover_contains": expect,
                        "hover": (h.get("result") or {}).get("contents"), "position_line0_col0": [h.get("position", {}).get("line0"), h.get("position", {}).get("col0")] if "position" in h else None,
                        "definition": (de.get("result") or {}).get("locations"),
                        "hover_has_expected": expect in ((h.get("result") or {}).get("contents") or "")})
        return out

    with ThreadPoolExecutor(args.jobs) as ex:
        for lst in ex.map(nav_work, nav_specs):
            own_nav += lst
    for r in own_nav:
        if not r["hover_has_expected"]:
            own_findings.append({"case": r["case"], "profile": r["profile"], "side": "hover", "kind": "HOVER_UNEXPECTED",
                                 "detail": f"at {r['needle']!r} LSP line0:col0={r['position_line0_col0']}; hover={r['hover']!r}; expected to contain {r['expect_hover_contains']!r}"})
    res["own_controls"] = {"rows": own_rows, "nav": own_nav, "findings": own_findings}

    # counts
    orig_rows = [r for r in cmp_rows if r["set"] == "original"]
    ns_rows = [r for r in cmp_rows if r["set"] != "original"]
    res["counts"] = {
        "original_comparisons": len(orig_rows),
        "original_cli_same": sum(r["cli"] == "same" for r in orig_rows),
        "original_lsp_same": sum(r["lsp"] == "same" for r in orig_rows),
        "original_hover_same": sum(r.get("hover") == "same" for r in orig_rows),
        "original_definition_same": sum(r.get("definition") == "same" for r in orig_rows),
        "namespace_controls": len(ns_rows),
        "namespace_cli_same": sum(r["cli"] == "same" for r in ns_rows),
        "namespace_lsp_same": sum(r["lsp"] == "same" for r in ns_rows),
        "cli_eq_lsp_pairs_ok": sum(bool(r.get("cli_eq_lsp")) for r in cmp_rows),
        "cli_eq_lsp_pairs_total": len(cmp_rows),
        "native_runs": sum(len(v) for v in res["native"].values()),
        "native_runs_exit0_empty_stderr": sum(1 for v in res["native"].values() for r in v.values() if r["rc"] == 0 and r["stderr"] == ""),
        "native_vs_recorded_same": sum(r["same_as_recorded"] for r in nat_rows),
        "native_vs_recorded_total": len(nat_rows),
        "own_controls": len(OWN), "own_control_profile_runs": len(own_rows),
        "own_findings": len(own_findings),
        "mismatches_vs_recorded_or_readme": len(mismatches),
    }
    res["mismatches"] = mismatches
    json.dump(res, open(SCRATCH / "results.json", "w"), indent=1)
    print(json.dumps(res["counts"], indent=1))
    print("MISMATCHES:", len(mismatches), "OWN FINDINGS:", len(own_findings))
    for m in mismatches:
        print("MM", json.dumps(m)[:400])
    for f in own_findings:
        print("OWN", json.dumps(f)[:400])
    return 0


if __name__ == "__main__":
    sys.exit(main())
