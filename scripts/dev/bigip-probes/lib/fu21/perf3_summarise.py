# SPDX-License-Identifier: AGPL-3.0-or-later
"""Summarise a PERF-3 run: per-request record sequences from the raw records.

    python3 perf3_summarise.py <transcript stem>   # e.g. PERF-3-vm-profile-20261208T103406Z

Record fields (as observed): time_us, kind, virtual, subject, tmm_pid, flow_id,
client_addr, client_port, route_domain, vip_addr, vip_port, route_domain.
Records are ordered by time_us before grouping; a request is the records from
one RP_EVENT_ENTRY to the next RP_EVENT_EXIT.
Prints, per variant, the record kinds and subjects of one request, whether all
requests of each batch have the identical sequence, and the per-request counts.
"""

from __future__ import annotations

import sys
from collections import Counter
from pathlib import Path

RES = Path(__file__).resolve().parents[2] / "results" / "bigip-21-follow-up"


def requests(lines: list[str]) -> list[list[tuple[str, str]]]:
    out, cur = [], None
    for line in lines:
        f = line.split(",")
        if len(f) < 4:
            continue
        kind, subj = f[1], f[3]
        if kind == "RP_EVENT_ENTRY":
            cur = []
        if cur is not None:
            cur.append((kind, subj))
        if kind == "RP_EVENT_EXIT" and cur is not None:
            out.append(cur)
            cur = None
    if cur:
        out.append(cur + [("(incomplete)", "")])
    return out


def main() -> None:
    stem = sys.argv[1]
    variants = []
    for p in sorted(RES.glob(f"{stem}.*.first.records.txt")):
        variants.append(p.name[len(stem) + 1 :].split(".")[0])
    order = [
        "p1_base",
        "p1_getter",
        "p1_sw",
        "p1_mr",
        "p1_rb",
        "p1_ri",
        "p1_rbc",
        "p2_d1",
        "p2_d2",
        "p2_d1x2",
        "p2_cm",
        "p2_cn",
        "p2_cm2",
        "p2_cn2",
    ]
    variants.sort(key=lambda v: order.index(v) if v in order else 99)
    print(f"# PERF-3 summary of {stem}\n")
    print(
        "| variant | batch | requests with records | records/request | BYTECODE/request | identical sequences |"
    )
    print("|---|---|---|---|---|---|")
    seqs = {}
    for v in variants:
        for b in ("first", "warm1", "warm2", "warm3"):
            p = RES / f"{stem}.{v}.{b}.records.txt"
            # The HSL stream can deliver a block out of order (p2_cn2 warm1 in
            # 20261208T103406Z), so order by the record's own time field first.
            lines = [l for l in p.read_text().splitlines() if l.split(",")[0].isdigit()]
            reqs = requests(sorted(lines, key=lambda l: int(l.split(",")[0])))
            lens = Counter(len(r) for r in reqs)
            bc = Counter(sum(1 for k, _ in r if k == "RP_CMD_BYTECODE") for r in reqs)
            ident = len({tuple(r) for r in reqs}) == 1
            print(
                f"| {v} | {b} | {len(reqs)} | {dict(lens)} | {dict(bc)} | {'yes' if ident else 'no'} |"
            )
            if b == "first" and reqs:
                seqs[v] = reqs[0]
    print()
    for v in variants:
        print(f"## {v}: one request (first batch)\n")
        print("```text")
        for k, s in seqs.get(v, []):
            print(f"{k:18} {s}")
        print("```\n")


if __name__ == "__main__":
    main()
