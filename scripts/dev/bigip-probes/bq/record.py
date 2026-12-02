# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Turn one probe run into a Tcl execution evidence file (docs/design/contracts/tcl-execution-evidence.md)."""

from __future__ import annotations

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "scripts/dev"))
from tcl_evidence_format import markdown_block, validate_document  # noqa: E402

ENV = "BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned"

LEGEND = (
    "`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, "
    "followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the "
    "rules, when one was created. `TRAFFIC` is one client command run on the traffic host "
    "(192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the "
    "case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so "
    "line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line "
    "(`tm.rstcause.log`) for the probe virtual server or pool member from the same interval."
)


def conf_text(run: dict) -> str:
    """The exact configuration bytes the probe merged (rules, in attachment order)."""
    if run.get("script"):
        return run["script"]
    if run.get("via") == "rest" and len(run["rules"]) == 1:
        return next(iter(run["rules"].values()))
    return "".join(
        f"ltm rule {name} {{\n{body}\n}}\n" for name, body in run["rules"].items()
    )


def result_text(run: dict) -> str:
    out = []
    for i, ld in enumerate(run.get("load", [])):
        label = {"virtual": "VIRTUAL", "rest": "REST", "setup": "SETUP"}.get(
            ld.get("what"), "LOAD"
        )
        body = "\n".join(
            l
            for l in ld["out"].splitlines()
            if not l.startswith(("Loading configuration", "  /var/tmp/bnc_"))
        )
        out.append(f"{label} rc={ld['rc']}" + (f" {body}" if body else ""))
    for t in run.get("traffic", []):
        cmd = t["cmd"]
        txt = (t["out"] + t["err"]).rstrip("\n")
        out.append(f"TRAFFIC rc={t['rc']} $ {cmd}" + (("\n" + txt) if txt else ""))
    for line in run.get("log", []):
        out.append("LOG " + line)
    for line in run.get("errors", []):
        i = line.find("TCL error")
        out.append("TCLERR " + line[i:])
    for line in run.get("rst", []):
        out.append("RST " + line)
    for extra in run.get("extra", []):
        out.append(extra)
    if run.get("cleanup"):
        out.extend(run["cleanup"])
    return "\n".join(out) + "\n"


def write(
    slug: str,
    title: str,
    question: str,
    assumptions: str,
    run: dict,
    date: str = "2026-11-28",
    setup: str | None = None,
) -> Path:
    path = ROOT / "evidence/tcl" / f"bigip-{slug}.md"
    profiles = run.get("profiles")
    default_setup = (
        f"Run on {date} UTC against {ENV}. The fragment below was merged with "
        "`tmsh load sys config merge file` after every object name it uses was proved absent. "
        + (
            f"A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{{ {profiles} }}`, "
            "SNAT automap"
            + (
                " and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers "
                "`backend <path> <request headers>`)"
                if run.get("pool", True)
                else ", no pool"
            )
            + " then attached the rules "
            + (
                f"in the order `{' '.join(run['attach_rules'])}`. "
                if run.get("attach_rules")
                else "in the order shown. "
            )
            if profiles is not None and run.get("attach", True)
            else ""
        )
        + "Everything was deleted afterwards and proved absent; the configuration was never saved."
    )
    if run.get("retries"):
        assumptions = (
            assumptions.strip()
            + f" The case was repeated {len(run['retries'])} time(s) before this run "
            "because the server-side connection to the pool member failed in the infrastructure (`"
            + run["retries"][0]
            + "`); the earlier attempts are not results."
        )
    doc = (
        f"# {title}\n\n## Question\n\n{question.strip()}\n\n## Assumptions\n\n"
        f"{(setup or default_setup).strip()}\n\n"
        + (f"{assumptions.strip()}\n\n" if assumptions.strip() else "")
        + "## Script\n\n"
        + markdown_block(conf_text(run).encode(), "tcl-visible")
        + f"\n## Results\n\n### {ENV.split(',')[0]}, TMM\n\n"
        "- Recorded version: BIG-IP 21.1.0.1 build 0.0.26\n"
        "- Recorded input channel: `tmsh load sys config merge file`, client traffic, `/var/log/ltm`\n"
        "- Exit status: Not recorded\n- Standard output: Not recorded\n- Standard error: Not recorded\n"
        "- Recorded result:\n\n"
        + markdown_block(
            result_text(run).encode("utf-8", "surrogateescape"), "text-visible"
        )
        + f"\n{LEGEND}\n"
    )
    errs = validate_document(doc, path)
    if errs:
        raise SystemExit(f"{path}: {errs}")
    path.write_text(doc)
    return path


CTX_NAME = {
    "cli": "tmsh `cli script`",
    "iapp": "iApp implementation",
    "icall": "iCall script",
    "tmm": "TMM `RULE_INIT`",
    "tclsh8.4": "on-box `tclsh8.4`",
    "tclsh8.5": "on-box `tclsh8.5`",
}
CTX_CHANNEL = {
    "cli": "`tmsh run cli script`, standard output",
    "iapp": "`execute-action definition`, lines the implementation appended to a file under `/var/tmp`",
    "icall": "`tmsh generate sys icall event`, lines the script appended to a file under `/var/tmp`",
    "tmm": "rule load, `log local0.` lines in `/var/log/ltm`",
    "tclsh8.4": "process standard output",
    "tclsh8.5": "process standard output",
}


def ctx_result_text(res: dict) -> str:
    out = []
    for ld in res.get("load", []):
        body = "\n".join(
            l
            for l in ld["out"].splitlines()
            if not l.startswith(("Loading configuration", "  /var/tmp/bnc_"))
        )
        out.append(f"LOAD rc={ld['rc']}" + (f" {body}" if body else ""))
    if res.get("create_rc"):
        out.append(
            f"CREATE {res['create_rc']} $ {res['create']}"
            + (f"\n{res['create_out']}" if res.get("create_out") else "")
        )
        for l in res.get("log_create") or []:
            out.append("LOG(create) " + l)
    if res.get("run_rc"):
        out.append(
            f"RUN {res['run_rc']}"
            + (f" {res['run_out']}" if res.get("run_out") else "")
        )
    for l in res.get("stdout") or []:
        out.append("OUT " + l)
    for l in res.get("log") or []:
        out.append("LOG " + l)
    for l in res.get("scriptd_err") or []:
        out.append("SCRIPTD " + l)
    for e in res.get("extra", []):
        out.append(e)
    out.extend(res.get("cleanup") or [])
    return "\n".join(out) + "\n"


CTX_LEGEND = (
    "`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its "
    "message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and "
    "`CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; "
    "its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because "
    "scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is "
    "one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long "
    "result. `SCRIPTD` is another scriptd line from the same interval."
)


def write_context(
    slug: str,
    title: str,
    question: str,
    assumptions: str,
    res: dict,
    date: str = "2026-11-28",
) -> Path:
    ctx = res["context"]
    path = ROOT / "evidence/tcl" / f"bigip-{slug}.md"
    setup = f"Run on {date} UTC against {ENV}, in the {CTX_NAME[ctx]} context. " + (
        "The fragment below was merged with `tmsh load sys config merge file` after its object names were "
        "proved absent, executed, deleted and proved absent; the configuration was never saved."
        if ctx in ("cli", "iapp", "icall", "tmm")
        else "The script below was copied to the appliance and run."
    )
    doc = (
        f"# {title}\n\n## Question\n\n{question.strip()}\n\n## Assumptions\n\n{setup}\n\n{assumptions.strip()}\n\n"
        "## Script\n\n"
        + markdown_block(res["script"].encode(), "tcl-visible")
        + f"\n## Results\n\n### BIG-IP 21.1.0.1 build 0.0.26, {CTX_NAME[ctx]}\n\n"
        "- Recorded version: BIG-IP 21.1.0.1 build 0.0.26\n"
        f"- Recorded input channel: {CTX_CHANNEL[ctx]}\n"
        + (
            "- Exit status: decoded below\n- Standard output: decoded below\n- Standard error: Not recorded\n"
            if ctx in ("cli", "tclsh8.4", "tclsh8.5")
            else "- Exit status: Not recorded\n- Standard output: Not recorded\n- Standard error: Not recorded\n"
        )
        + "- Recorded result:\n\n"
        + markdown_block(
            ctx_result_text(res).encode("utf-8", "surrogateescape"), "text-visible"
        )
        + f"\n{CTX_LEGEND}\n"
    )
    errs = validate_document(doc, path)
    if errs:
        raise SystemExit(f"{path}: {errs}")
    path.write_text(doc)
    return path


def write_multi(
    slug: str,
    title: str,
    question: str,
    assumptions: str,
    runs: list[dict],
    date: str = "2026-11-28",
) -> Path:
    """Several merges in one ordered case (setup rule, then a check rule): one script block holds every fragment in
    the order it was merged; the result block is split per merge."""
    path = ROOT / "evidence/tcl" / f"bigip-{slug}.md"
    script = "".join(conf_text(r) for r in runs)
    res = []
    for i, r in enumerate(runs, 1):
        res.append(f"=== merge {i}: {', '.join(r['rules'])}")
        res.append(result_text(r).rstrip("\n"))
    setup = (
        f"Run on {date} UTC against {ENV}. Each fragment below was merged with `tmsh load sys config merge file` "
        "after its object names were proved absent, exercised, deleted and proved absent, in the order shown "
        "(`=== merge n`). A merge with traffic was attached to `/Common/bnc_vs` on 192.168.9.24:19912 (`tcp` and "
        "`http` profiles, SNAT automap; with pool `/Common/bnc_pool` for the first merge of a step, none for the "
        "check rule, which answers with `HTTP::respond`). The configuration was never saved."
    )
    doc = (
        f"# {title}\n\n## Question\n\n{question.strip()}\n\n## Assumptions\n\n{setup}\n\n{assumptions.strip()}\n\n"
        "## Script\n\n"
        + markdown_block(script.encode(), "tcl-visible")
        + "\n## Results\n\n### BIG-IP 21.1.0.1 build 0.0.26, TMM\n\n"
        "- Recorded version: BIG-IP 21.1.0.1 build 0.0.26\n"
        "- Recorded input channel: `tmsh load sys config merge file`, client traffic, `/var/log/ltm`\n"
        "- Exit status: Not recorded\n- Standard output: Not recorded\n- Standard error: Not recorded\n"
        "- Recorded result:\n\n"
        + markdown_block(
            ("\n".join(res) + "\n").encode("utf-8", "surrogateescape"), "text-visible"
        )
        + f"\n{LEGEND}\n"
    )
    errs = validate_document(doc, path)
    if errs:
        raise SystemExit(f"{path}: {errs}")
    path.write_text(doc)
    return path
