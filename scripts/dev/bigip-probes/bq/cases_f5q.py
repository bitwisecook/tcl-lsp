# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""experiments/name-handling/f5/questions: frame-local geometry, SSA empty names, original formal names.

The three finite sources are the probes those question files named (recovered from git history at
6867de16e0, 89fcc1e5e3 and be8a07ac57). Each runs unchanged except that `puts` becomes the context's emitter:
`puts [list ...]` -> `bq_emit out [list ...]`. In TMM the whole adapted source is carried as hexadecimal and
evaluated from a variable in RULE_INIT, because the rule loader refuses a literal `proc` inside a `when` body.
"""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path

import lab

SOURCES = {
    "frame-local-name-geometry": r"""proc run_case {label formals body argv} {
    set createCode [catch [list proc observed $formals $body] result]
    set invokeCode unavailable
    if {$createCode == 0} {
        set invokeCode [catch [linsert $argv 0 observed] result]
    }
    puts [list $label $createCode $invokeCode $result]
    catch {rename observed {}}
}
run_case empty_bound [list {}] {return ${}} [list VALUE]
run_case empty_unbound {} {return ${}} {}
run_case empty_written {} {set {} VALUE; return ${}} {}
run_case dollar_bound [list {$name}] {return ${$name}} [list VALUE]
run_case dollar_not_bound [list name] {return ${$name}} [list VALUE]
run_case unbraced_name_not_bound [list {$name}] {return $name} [list VALUE]
run_case qualified_unbound {} {return ${inner::value}} {}
run_case qualified_written {} {set {inner::value} VALUE; return ${inner::value}} {}
set {} GLOBAL
run_case empty_local_shadow {} {set {} LOCAL; return ${}} {}
puts [list global_empty_after ${}]
run_case empty_does_not_inherit_global {} {return ${}} {}
unset {}
""",
    "ssa-empty-read-write-names": r"""proc run {label body} {
 set code [catch [list uplevel 1 $body] result]
 puts [list $label $code $result]
}
run empty_incr {set {} 4; incr {}; set {}}
run empty_foreach {foreach {{}} {VALUE} {set saved ${}}; set saved}
run dollar_dict_with {set {$name} {key VALUE}; dict with {$name} {set saved $key}; set saved}
run empty_dict_with {set {} {key VALUE}; dict with {} {set saved $key}; set saved}
run literal_dollar_foreach {foreach {{$name}} {VALUE} {set saved ${$name}}; set saved}
""",
    "original-formal-name-source": r"""proc p {first {"as" ""} {third value}} {return FIRST}
puts [list defaults_and_quoted [info args p]]
proc p "other {last default}" {return SECOND}
puts [list quoted_parent [info args p]]
proc p "first\x20second" {return VALUE}
puts [list escaped_parent [info args p]]
proc p {"as" value extra} {return 1}
puts [list quoted_marker [info args p]]
""",
}

QUESTIONS = {
    "frame-local-name-geometry": (
        "`experiments/name-handling/f5/questions/frame-local-name-geometry.md`: does an empty procedure-local name shadow "
        "an empty global without changing it; does an unbound procedure read of `${}` ignore an existing empty global; are "
        "an empty formal, a `$name` formal and a `name` formal accepted and which local does each body read; is a relative "
        "`inner::value` name activation-local or namespace-owned? The compiler's frame-local name model needs the F5 answer."
    ),
    "ssa-empty-read-write-names": (
        "`experiments/name-handling/f5/questions/ssa-empty-read-write-names.md`: can `set`/`incr` access the empty variable "
        "name (does the captured result equal 5); does `foreach` with a literal empty name bind the value read by `${}`; does "
        "`dict with` preserve the literal `{$name}` and the empty name; does `foreach` keep `{$name}` distinct from `name`? "
        "The SSA builder's handling of empty and literal-dollar names needs the F5 answer."
    ),
    "original-formal-name-source": (
        "`experiments/name-handling/f5/questions/original-formal-name-source.md`: what exact decoded parameter names does "
        "`info args` report for each quoted, defaulted or escaped formal-list form, and does a repeated definition affect "
        "only the current command?"
    ),
}

CTXS = [
    "tmm",
    "cli",
    "iapp",
    "icall",
    "cli-hex",
    "iapp-hex",
    "icall-hex",
    "tclsh8.4",
    "tclsh8.5",
]


def adapt(src: str) -> str:
    return src.replace("puts [list", "bq_emit out [list")


def tmm_rule(src: str) -> str:
    inner = (
        "proc bq_emit {label value} { regsub -all {[\\r\\n]+} $value { / } value; "
        'log local0. "BQ|tmm[TMM::cmp_unit]|[incr ::bq_seq]|$label|$value" }\nset ::bq_seq 0\n'
        + adapt(src)
    )
    hexs = inner.encode().hex()
    return (
        "when RULE_INIT {\n    set bq_src [binary format H* " + hexs + "]\n"
        "    set bq_c [catch {uplevel #0 $bq_src} bq_r]\n"
        "    regsub -all {[\\r\\n]+} $bq_r { / } bq_r\n"
        '    log local0. "BQ|tmm[TMM::cmp_unit]|end|$bq_c|$bq_r"\n}'
    )


def hex_body(src: str, ctx: str) -> str:
    """The adapted source carried as hexadecimal and evaluated at the global level; the context's emitter is
    defined before it. Used where the unchanged source was refused by the context's load-time checks."""
    return (
        "set bq_src [binary format H* " + adapt(src).encode().hex() + "]\n"
        'set bq_c [catch {uplevel #0 $bq_src} bq_r]\nbq_emit end "$bq_c|$bq_r"'
    )


def run(name: str, ctx: str) -> dict:
    if ctx.endswith("-hex"):
        base = ctx[:-4]
        body = hex_body(SOURCES[name], base)
        r = {"cli": lab.run_cli, "iapp": lab.run_iapp, "icall": lab.run_icall}[base](
            body
        )
        r["context"] = base
        r["variant"] = "hex"
        return r
    src = adapt(SOURCES[name])
    if ctx == "tmm":
        rule = tmm_rule(SOURCES[name])
        n = "/Common/bnc_rq"
        lab.require_absent(("ltm rule", n))
        res = {"context": "tmm", "script": f"ltm rule {n} {{\n{rule}\n}}\n"}
        try:
            mark = lab.log_mark()
            rc, out = lab.load(res["script"])
            res["load"] = [{"rc": rc, "out": out}]
            import time

            time.sleep(2)
            res["log"] = sorted(
                {l[l.find("BQ|") :] for l in lab.log_since(mark, "BQ|tmm")}
            )
        finally:
            res["cleanup"] = lab.delete(("ltm rule", n))
        return res
    if ctx == "cli":
        return lab.run_cli(src + "\nbq_emit done 1")
    if ctx == "iapp":
        return lab.run_iapp(src + "\nbq_emit done 1")
    if ctx == "icall":
        return lab.run_icall(src + "\nbq_emit done 1")
    return lab.run_tclsh(ctx[len("tclsh") :], src + "\nbq_emit done 1")


def main() -> int:
    runs = Path(os.environ.get("BQ_RUNS", "/tmp/claude-501/bq/runs"))
    names = [a for a in sys.argv[1:] if a in SOURCES] or list(SOURCES)
    ctxs = [a for a in sys.argv[1:] if a in CTXS] or CTXS
    for name in names:
        for ctx in ctxs:
            r = run(name, ctx)
            r.update(set=name, title=f"F5 question: {name}", question=QUESTIONS[name])
            (runs / f"f5q-{name}-{ctx}.json").write_text(json.dumps(r, indent=1))
            print("==", name, ctx, r.get("load"), r.get("run_rc"))
            for l in r.get("stdout") or r.get("log") or []:
                print("  ", l[:300])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
