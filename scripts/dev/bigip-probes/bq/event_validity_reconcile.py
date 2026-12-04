#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Three-way comparison of per-event command validity on 21.1: checker tables, measured loader, LSP registry.

Inputs:
  --oracle     oracle.tsv from `open-questions/irule-oracle.tcl` (EVENT, COMMAND, valid|invalid|invalid-warn,
               profile requirement, licences, proxy); derived from F5 source, kept outside the repository
  --matrix     scripts/dev/bigip-probes/results/21.1-event-matrix.json (bare command in `if {0}` per event,
               loader verdict)
  --registry   output of `cargo run -p tcl-registry --example dump_irules_surface` fed with the oracle's
               command names (one JSON object per line with `in_registry` and `legal_events`)
  --out        JSON report

Only cells whose event is in the measured matrix and whose command is in all three sources are compared. The
loader's `invalid-warn` (the rule loads; the JET checker objects, the legacy checker passes) counts as "loads".
A registry-illegal cell the loader accepts is split by whether the checker attaches a profile requirement to that
cell (an attach-time dependency the registry folds into legality) or not.

The checker tables are derived from F5 source and stay outside the repository: the report carries the checker's
verdict only for the cells where it disagrees with the measured loader, and otherwise only whether a cell has a
checker profile dependency (which list a cell falls in).
"""

import argparse
import collections
import json


def main() -> int:
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    for a in ("oracle", "matrix", "registry", "out"):
        ap.add_argument("--" + a, required=True)
    a = ap.parse_args()

    oracle, oprof = {}, {}
    with open(a.oracle) as _file_stream:
        for line in _file_stream:
            f = line.rstrip("\n").split("\t")
            if len(f) >= 3:
                oracle[(f[0], f[1])] = f[2]
                oprof[(f[0], f[1])] = f[3].strip() if len(f) > 3 else ""
    with open(a.matrix) as _json_stream:
        mx = json.load(_json_stream)
    cmds = mx["commands"]
    loader = {}
    for e in mx["events"]:
        inv = set(mx["invalid"].get(e, []))
        warn = set(mx["invalid_warn"].get(e, []))
        for i, c in enumerate(cmds):
            loader[(e, c)] = (
                "invalid" if i in inv else "invalid-warn" if i in warn else "valid"
            )
    reg = {}
    with open(a.registry) as _file_stream:
        for line in _file_stream:
            r = json.loads(line)
            if r.get("in_registry"):
                reg[r["name"]] = set(r.get("legal_events") or [])

    events = sorted(mx["events"])
    o_cmds = {c for _, c in oracle}
    common = sorted(set(cmds) & o_cmds & set(reg))
    rep: dict = {
        "inputs": {"oracle": a.oracle, "matrix": a.matrix, "registry": a.registry},
        "events": len(events),
        "commands": {
            "matrix": len(cmds),
            "oracle": len(o_cmds),
            "registry": len(reg),
            "common": len(common),
        },
        "only_in": {
            "matrix_not_oracle": sorted(set(cmds) - o_cmds),
            "matrix_not_registry": sorted(set(cmds) - set(reg)),
            "oracle_not_matrix": sorted(o_cmds - set(cmds)),
            "registry_not_matrix": sorted(set(reg) - set(cmds) - o_cmds),
        },
    }

    def loads(v):
        return v in ("valid", "invalid-warn")

    conf = collections.Counter()
    ol_dis, rl_perm, rl_strict_prof, rl_strict_noprof = [], [], [], []
    ro_dis = collections.Counter()
    for c in common:
        for e in events:
            o = oracle.get((e, c))
            l = loader[(e, c)]
            r = e in reg[c]
            if o is None:
                continue
            conf[(o, l, "legal" if r else "illegal")] += 1
            if o != l:
                ol_dis.append(
                    {
                        "event": e,
                        "command": c,
                        "oracle": o,
                        "loader": l,
                        "registry": "legal" if r else "illegal",
                        "oracle_profiles": oprof[(e, c)],
                    }
                )
            if r and l == "invalid":
                rl_perm.append({"event": e, "command": c})
            if not r and loads(l):
                (rl_strict_prof if oprof[(e, c)] else rl_strict_noprof).append(
                    {"event": e, "command": c, "loader": l}
                )
            if loads(o) != r:
                ro_dis[
                    "registry-legal/oracle-invalid"
                    if r
                    else "registry-illegal/oracle-loads"
                ] += 1

    rep["confusion"] = [
        {"oracle": k[0], "loader": k[1], "registry": k[2], "cells": v}
        for k, v in sorted(conf.items())
    ]
    rep["cells"] = sum(conf.values())
    rep["oracle_vs_loader"] = {"disagree": len(ol_dis), "cells": ol_dis}

    def group(rows, key):
        g = collections.Counter(r[key] for r in rows)
        return [{key: k, "cells": v} for k, v in g.most_common()]

    rep["registry_vs_loader"] = {
        "registry_legal_loader_invalid": {
            "count": len(rl_perm),
            "by_command": group(rl_perm, "command"),
            "by_event": group(rl_perm, "event"),
            "cells": rl_perm,
        },
        "registry_illegal_loader_loads_with_profile_dep": {
            "count": len(rl_strict_prof),
            "by_command": group(rl_strict_prof, "command"),
            "by_event": group(rl_strict_prof, "event"),
            "cells": rl_strict_prof,
        },
        "registry_illegal_loader_loads_no_profile_dep": {
            "count": len(rl_strict_noprof),
            "by_command": group(rl_strict_noprof, "command"),
            "by_event": group(rl_strict_noprof, "event"),
            "cells": rl_strict_noprof,
        },
    }
    rep["registry_vs_oracle"] = dict(ro_dis)
    with open(a.out, "w") as _json_stream:
        json.dump(rep, _json_stream, separators=(",", ":"))
    print("cells", rep["cells"], "common commands", len(common), "events", len(events))
    print("oracle vs loader disagreements", len(ol_dis))
    print("registry legal / loader invalid", len(rl_perm))
    print("registry illegal / loader loads, profile dep", len(rl_strict_prof))
    print("registry illegal / loader loads, no profile dep", len(rl_strict_noprof))
    print("registry vs oracle", dict(ro_dis))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
