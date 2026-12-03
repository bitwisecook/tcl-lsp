#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Measure how BIG-IP processes each iRule command's arguments, at load time and at run time.

Input: the rule checker's grammar (one signature per form, in the checker's notation: `[…]` optional, `(a | b)` choice,
`{…}*` repeated set, `X ...` repetition, `UPPER` placeholder) and its macro table (placeholder -> base type and
validator). Both are extracted from libtclCheck_tcl and kept outside this repository; pass their paths with
--grammar/--macros. Nothing from them is written here except command names, the generated calls and the appliance's
own messages.

For each form a generator builds calls: the minimal valid call (required parts only, each placeholder given a value of
its type), each optional part added, each choice alternative, a wrong-type value per validated placeholder, a missing
final required argument and one extra argument. Each call is then
  loader:  loaded literally inside `when EVENT { if {0} { CALL } }` with `tmsh load … verify` (one call per rule), and
  runtime: run in that event on a real connection through `eval` (which the loader does not check), result or error
           logged.

Usage: argspec.py --grammar G --macros M --event HTTP_REQUEST --profiles 'tcp {} http {}' CMD [CMD ...] > out.json
"""

from __future__ import annotations

import argparse
import io
import itertools
import json
import re
import subprocess
import sys
import tarfile
import time

import lab

# ---------------------------------------------------------------- signature parsing


def tokenize(sig: str) -> list[str]:
    return re.findall(r"\.\.\.|'[^']*'|[\[\](){}|*]|[^\s\[\](){}|*']+", sig)


def parse(tokens: list[str]):
    """Node: ("seq", [nodes]) | ("opt", node) | ("alt", [nodes]) | ("rep", node) | ("lit", w) | ("ph", NAME) | ("more", node)."""
    pos = 0

    def seq(stop):
        nonlocal pos
        items = [[]]
        while pos < len(tokens) and tokens[pos] not in stop:
            t = tokens[pos]
            if t == "|":
                pos += 1
                items.append([])
                continue
            pos += 1
            if t == "[":
                n = ("opt", seq({"]"}))
                pos += 1
            elif t == "(":
                n = seq({")"})
                pos += 1
            elif t == "{":
                n = seq({"}"})
                pos += 1
                if pos < len(tokens) and tokens[pos] == "*":
                    pos += 1
                    n = ("rep", n)
            elif t == "...":
                if items[-1]:
                    items[-1][-1] = ("more", items[-1][-1])
                continue
            elif re.fullmatch(r"[A-Z][A-Z0-9_]*", t):
                n = ("ph", t)
            else:
                n = ("lit", t.strip("'"))
            items[-1].append(n)
        alts = [("seq", i) for i in items]
        return alts[0] if len(alts) == 1 else ("alt", alts)

    return seq(set())


# ---------------------------------------------------------------- values per type

GOOD = {
    "ANY_CHARS": "abc",
    "NONNEGATIVE_INTEGER": "5",
    "UNSIGNED_INT": "5",
    "INTEGER": "5",
    "BOOLEAN": "1",
    "IP_ADDR": "10.1.2.3",
    "PORT": "80",
    "TIMEOUT": "10",
    "LENGTH": "4",
    "OFFSET": "0",
    "INDEX": "0",
    "HTTP_HEADER_NAME": "X-Bq",
    "HEADER_NAME": "X-Bq",
    "HTTP_HEADER_VALUE": "v1",
    "HEADER_VALUE": "v1",
    "COOKIE_NAME": "bqc",
    "URI_STRING": "/a/b.html?x=1&y=2",
    "HTTP_STATUS_CODE": "200",
    "STATUS_CODE": "200",
    "VALUE": "v1",
    "NAME": "bqn",
    "KEY": "bqk",
    "CONTENT": "body",
    "IP_ADDR_MASK": "10.0.0.0/8",
    "IP_MASK": "255.0.0.0",
    "BINARY_FIELD": "abcd",
    "PARAMETER_NAME": "x",
    "ATTRIBUTE": "path",
    "DEPTH": "1",
    "START": "1",
    "END": "2",
}


# Objects named by object-typed arguments (macro column 4, `save_object_dependency TYPE`). The loader checks that they
# exist. Overridable with --objects JSON.
OBJECTS = {
    "vlan": "/Common/internal",
    "pool": "/Common/bnc_apool",
    "value_list": "/Common/bnc_adg",
    "profile_auth": "/Common/ldap",
    "dosl7_profile": "/Common/dos",
    "profile_persist": "/Common/cookie",
}
BASE_GOOD = {
    "ZERO_ONE": "1",
    "POSITIVE_INTEGER": "5",
    "IP_TUPLE": "10.1.2.3:80",
    "VARIABLE": "bqv",
    "PORT": "80",
    "IP_ADDR": "10.1.2.3",
}


def resolve(name: str, cmd: str, macros: dict, depth: int = 0) -> dict:
    m = macros.get(f"{cmd}_{name}") or macros.get(name) or {}
    base = m.get("base", "")
    if (
        depth < 5
        and base
        and re.fullmatch(r"[A-Z][A-Z0-9_]*", base)
        and base not in GOOD
        and base not in BASE_GOOD
        and base
        not in (
            "ANY_CHARS",
            "NONNEGATIVE_INTEGER",
            "UNSIGNED_INT",
            "INTEGER",
            "BOOLEAN",
        )
        and (macros.get(base))
    ):
        inner = resolve(base, cmd, macros, depth + 1)
        return {
            "base": inner.get("base", base),
            "check": m.get("check") or inner.get("check", ""),
            "obj": m.get("obj") or inner.get("obj", ""),
        }
    return m


def enum_alts(base: str) -> list[str]:
    """Top-level alternatives of a `(a|b|c)` macro syntax."""
    s = base.strip()
    if s.startswith("(") and s.endswith(")"):
        s = s[1:-1]
    out, depth, cur = [], 0, ""
    for ch in s:
        if ch == "|" and depth == 0:
            out.append(cur.strip())
            cur = ""
            continue
        depth += ch in "([{"
        depth -= ch in ")]}"
        cur += ch
    out.append(cur.strip())
    return [a for a in out if a]


def value_for(ph: str, cmd: str, macros: dict) -> tuple[str, str | None, str]:
    """(good value, bad value or None, type description) for a placeholder."""
    m = resolve(ph, cmd, macros)
    base, chk, obj = m.get("base", ""), m.get("check", ""), m.get("obj", "")
    good, bad = GOOD.get(ph) or BASE_GOOD.get(base) or GOOD.get(base) or "abc", None
    desc = " ".join(x for x in (base, chk, obj) if x) or "untyped"
    if base.startswith("("):
        alts = enum_alts(base)
        lit = next((a for a in alts if re.fullmatch(r"[A-Za-z0-9_.-]+", a)), None)
        if lit:
            return lit, "bqbad", desc
    if obj:
        typ = obj.split()[-1]
        return OBJECTS.get(typ, f"/Common/bnc_{typ}"), "/Common/bnc_none", desc
    if "jet_checkIntRange" in chk:
        lo_hi = re.findall(r"-?\d+", chk)
        if len(lo_hi) >= 2:
            good, bad = lo_hi[0], str(int(lo_hi[1]) + 1)
        else:
            good, bad = "5", "x"
    elif "jet_checkIpAddress" in chk or base == "IP_ADDR":
        good, bad = "10.1.2.3", "not-an-ip"
    elif "jet_checkIpPort" in chk:
        good, bad = "80", "70000"
    elif "jet_checkBoolean" in chk or base == "BOOLEAN":
        good, bad = "1", "maybe"
    elif base in (
        "NONNEGATIVE_INTEGER",
        "UNSIGNED_INT",
        "INTEGER",
        "POSITIVE_INTEGER",
        "ZERO_ONE",
        "PORT",
    ):
        bad = "x"
    return good, bad, desc


# ---------------------------------------------------------------- case generation


def minimal(n, cmd, macros):
    k = n[0]
    if k == "seq":
        return [w for c in n[1] for w in minimal(c, cmd, macros)]
    if k in ("opt", "rep"):
        return []
    if k == "alt":
        return minimal(n[1][0], cmd, macros)
    if k == "more":
        return minimal(n[1], cmd, macros)
    if k == "lit":
        return [n[1]]
    return [value_for(n[1], cmd, macros)[0]]


def variants(n, cmd, macros, path=""):
    """Yield (label, words) alternatives for the node, each a single change from minimal."""
    k = n[0]
    if k == "seq":
        base = [minimal(c, cmd, macros) for c in n[1]]
        for i, c in enumerate(n[1]):
            for lab_, words in variants(c, cmd, macros, f"{path}.{i}"):
                yield (
                    lab_,
                    [w for j, b in enumerate(base) for w in (words if j == i else b)],
                )
    elif k in ("opt", "rep"):
        inner = n[1]
        for lab_, words in [("present", minimal(inner, cmd, macros))] + list(
            variants(inner, cmd, macros, path)
        ):
            yield f"{path} {k}:{lab_}", words
    elif k == "alt":
        for i, a in enumerate(n[1]):
            yield f"{path} alt{i}", minimal(a, cmd, macros)
            for lab_, words in variants(a, cmd, macros, f"{path}.a{i}"):
                yield lab_, words
    elif k == "more":
        m = minimal(n[1], cmd, macros)
        yield f"{path} repeat", m + m
    elif k == "ph":
        _good, bad, typ = value_for(n[1], cmd, macros)
        if bad is not None:
            yield f"{path} {n[1]}=bad({typ})", [bad]


def cases(cmd: str, sig: str, macros: dict) -> list[dict]:
    tree = parse(tokenize(sig))
    base = minimal(tree, cmd, macros)
    out = [{"label": "minimal", "args": base}]
    for lab_, words in itertools.islice(variants(tree, cmd, macros), 60):
        out.append({"label": lab_.strip(), "args": words})
    req = [w for w in base]
    if req:
        out.append({"label": "missing-last", "args": req[:-1]})
    out.append({"label": "extra", "args": base + ["bqextra"]})
    seen, uniq = set(), []
    for c in out:
        key = tuple(c["args"])
        if key not in seen:
            seen.add(key)
            uniq.append(c)
    return uniq


# ---------------------------------------------------------------- measuring


def tcl_word(w: str) -> str:
    return w if re.fullmatch(r"[A-Za-z0-9_.:/?&=*-]+", w) else "{" + w + "}"


def loader(event: str, calls: list[str]) -> list[dict]:
    files, lines = {}, []
    for i, c in enumerate(calls):
        files[f"j{i}.conf"] = (
            f"ltm rule /Common/bnc_ras {{\nwhen {event} {{\n  if {{0}} {{\n    {c}\n  }}\n}}\n}}\n"
        )
        lines.append(
            f'run util bash -c "echo ===J {i}"\nload sys config merge file /var/tmp/bnc_ras/j{i}.conf verify'
        )
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w") as t:
        for name, txt in list(files.items()) + [
            ("batch.tmsh", "\n".join(lines) + "\n")
        ]:
            d = txt.encode()
            ti = tarfile.TarInfo(name)
            ti.size, ti.mtime = len(d), 1700000000
            t.addfile(ti, io.BytesIO(d))
    subprocess.run(
        [
            *lab.SSH,
            lab.BIGIP,
            "rm -rf /var/tmp/bnc_ras && mkdir -p /var/tmp/bnc_ras && tar -C /var/tmp/bnc_ras -xf -",
        ],
        input=buf.getvalue(),
        check=True,
    )
    r = lab.bigip(
        "cd /var/tmp/bnc_ras && tmsh -q < batch.tmsh 2>&1; rm -rf /var/tmp/bnc_ras",
        timeout=3600,
    ).stdout
    parts = re.split(r"^===J (\d+)$", r, flags=re.MULTILINE)
    out = [None] * len(calls)
    for k in range(1, len(parts) - 1, 2):
        m = parts[k + 1]
        msgs = re.findall(r"bnc_ras:\d+: (error|warning): \[([^\]]*)\]", m)
        verdict = "error" if "Unexpected Error" in m else ("warning" if msgs else "ok")
        out[int(parts[k])] = {
            "verdict": verdict,
            "messages": [f"{a}: {b}" for a, b in msgs],
        }
    return out


def runtime(event: str, profiles: str, calls: list[str], traffic: str) -> list[dict]:
    body = [f"when {event} {{", "  set bq_o {}"]
    for i, c in enumerate(calls):
        body.append(
            f"  set bq_c {{{c}}}; set bq_rc [catch {{eval $bq_c}} bq_r]; regsub -all {{[\\r\\n]+}} $bq_r {{ / }} bq_r"
        )
        body.append(f'  log local0. "BNCas|{i}|$bq_rc|[string range $bq_r 0 300]|end"')
    if event.startswith("HTTP_REQUEST"):
        body.append("  catch {HTTP::respond 200 content ok}")
    body.append("}")
    r = lab.run_case(
        {"/Common/bnc_ras": "\n".join(body)},
        [traffic],
        "BNCas",
        profiles=profiles,
        pool=False,
        wait=4,
    )
    out = [None] * len(calls)
    for l in r["log"]:
        l = l[l.find("BNCas|") :]
        p = l.split("|")
        if len(p) >= 4 and p[-1] == "end":
            out[int(p[1])] = {"rc": int(p[2]), "result": "|".join(p[3:-1])}
    return out


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--grammar", required=True)
    ap.add_argument("--macros", required=True)
    ap.add_argument("--event", default="HTTP_REQUEST")
    ap.add_argument("--profiles", default="tcp {} http {}")
    ap.add_argument(
        "--traffic",
        default="curl -sS -m5 -o /dev/null -H 'Host: bq.example' -H 'Cookie: bqc=c1' 'http://192.168.9.24:19912/a/b.html?x=1&y=2'",
    )
    ap.add_argument("commands", nargs="+")
    a = ap.parse_args()
    with open(a.grammar) as _json_stream:
        grammar = json.load(_json_stream)["commands"]
    macros = {}
    with open(a.macros) as _file_stream:
        for line in _file_stream:
            f = line.rstrip("\n").split("\t")
            macros[f[0]] = {
                "base": f[1] if len(f) > 1 else "",
                "check": f[2] if len(f) > 2 else "",
                "obj": f[3] if len(f) > 3 else "",
            }
    plan = []
    for cmd in a.commands:
        for fi, form in enumerate(grammar[cmd]["forms"]):
            for c in cases(cmd, form["signature"], macros):
                plan.append(
                    {
                        "command": cmd,
                        "form": fi,
                        **c,
                        "call": " ".join([cmd] + [tcl_word(w) for w in c["args"]]),
                    }
                )
    calls = [p["call"] for p in plan]
    ld = loader(a.event, calls)
    rt = runtime(a.event, a.profiles, calls, a.traffic)
    for p, l, r in zip(plan, ld, rt):
        p["loader"], p["runtime"] = l, r
    json.dump(
        {"event": a.event, "profiles": a.profiles, "cases": plan}, sys.stdout, indent=1
    )
    return 0


if __name__ == "__main__" and not (
    len(sys.argv) > 1
    and sys.argv[1] in ("all", "runtime", "refine", "refine2", "module", "force")
):
    raise SystemExit(main())


# ---------------------------------------------------------------- forced-event runtime (record an outcome for every command)

FORCE_SETUPS = {
    "HTTP_REQUEST": (
        "tcp {} http {}",
        "curl -sS -m8 -o /dev/null 'http://192.168.9.24:19912/a?q=1'",
        True,
        "",
    ),
    "STREAM": (
        "tcp {} http {} /Common/bnc_stream {}",
        "curl -sS -m8 -o /dev/null 'http://192.168.9.24:19912/a?q=1'",
        True,
        "",
    ),
}


def main_force() -> int:
    """argspec.py force IN_JSON --event EV --commands C [C ...] [--profiles P] [--extra-conf FILE] [--extra-obj type path]...
    Runs every case of the named commands in EV through eval, recording runtime_module={event,result}. Bypasses the
    loader event check, so a command out of its protocol records TMM's actual response."""
    ap = argparse.ArgumentParser()
    ap.add_argument("mode")
    ap.add_argument("in_json")
    ap.add_argument("--event", default="HTTP_REQUEST")
    ap.add_argument("--commands", nargs="+", required=True)
    ap.add_argument("--profiles")
    ap.add_argument("--traffic")
    ap.add_argument("--vs-extra", default="")
    ap.add_argument("--setup-conf")
    ap.add_argument("--extra-obj", nargs=2, action="append", default=[])
    ap.add_argument("--chunk", type=int, default=10)
    ap.add_argument("--label", default="forced")
    a = ap.parse_args()
    prof, traf, pool, vsx = FORCE_SETUPS.get(
        a.event,
        (
            "tcp {} http {}",
            "curl -sS -m8 -o /dev/null 'http://192.168.9.24:19912/a?q=1'",
            True,
            "",
        ),
    )
    prof = a.profiles or prof
    traf = a.traffic or traf
    vsx = a.vs_extra or vsx
    with open(a.in_json) as _json_stream:
        d = json.load(_json_stream)
    cases = d["cases"]
    idx = [i for i, c in enumerate(cases) if c["command"] in set(a.commands)]
    extra = [tuple(x) for x in a.extra_obj]
    lab.require_absent(*extra)
    lab.ensure_backend()
    if a.setup_conf:
        with open(a.setup_conf) as _file_stream:
            rc, out = lab.load(_file_stream.read())
        assert rc == 0, out
    done = 0
    try:
        for k in range(0, len(idx), a.chunk):
            chunk = idx[k : k + a.chunk]
            lines = [f"when {a.event} {{"]
            for i in chunk:
                lines.append(
                    f"  set c {{{cases[i]['call']}}}; set rc [catch {{eval $c}} r]; regsub -all {{[\r\n|]+}} $r {{ / }} r"
                )
                lines.append(
                    f'  log local0. "BNCfo|{i}|$rc|[string range $r 0 160]|end"'
                )
            lines.append("}")
            r = lab.run_case(
                {"/Common/bnc_rfo": "\n".join(lines)},
                [traf],
                "BNCfo",
                profiles=prof,
                pool=pool,
                wait=4,
                vs_extra=vsx,
            )
            for l in r.get("log", []):
                l = l[l.find("BNCfo|") :]
                p = l.split("|")
                if len(p) >= 4 and p[-1] == "end" and p[1].isdigit():
                    cases[int(p[1])]["runtime_module"] = {
                        "rc": int(p[2]),
                        "result": "|".join(p[3:-1]),
                        "event": a.event,
                        "module": a.label,
                    }
            done = min(k + a.chunk, len(idx))
            print(
                f"{a.label} {a.event}: {done}/{len(idx)} load={[x['rc'] for x in r.get('load', [])]}",
                file=sys.stderr,
                flush=True,
            )
    finally:
        lab.delete(*extra)
    json.dump(d, sys.stdout)
    return 0


if __name__ == "__main__" and len(sys.argv) > 1 and sys.argv[1] == "force":
    raise SystemExit(main_force())


# ---------------------------------------------------------------- all commands, loader layer only


def valid_event(
    cmd: str, form_words: list[str], ev_matrix: dict, sub_matrix: dict
) -> str | None:
    """An event in which the loader accepted this command (and this subcommand form) with no arguments: HTTP_REQUEST,
    CLIENT_ACCEPTED or RULE_INIT when possible, otherwise the first valid one."""
    cmds = ev_matrix["commands"]
    bad = set()
    if cmd in cmds:
        i = cmds.index(cmd)
        bad = {e for e, v in ev_matrix["invalid"].items() if i in v}
    else:
        return None
    sub = " ".join([cmd] + form_words[:1]) if form_words else cmd
    bad |= {e for e, f in sub_matrix["not_valid"].items() if f.get(sub) == "invalid"}
    good = [e for e in ev_matrix["events"] if e not in bad]
    for pref in ("HTTP_REQUEST", "CLIENT_ACCEPTED", "RULE_INIT"):
        if pref in good:
            return pref
    return good[0] if good else None


def main_all() -> int:
    """argspec.py all --grammar G --macros M --matrix-dir RESULTS > out.json"""
    ap = argparse.ArgumentParser()
    ap.add_argument("mode")
    ap.add_argument("--grammar", required=True)
    ap.add_argument("--macros", required=True)
    ap.add_argument("--matrix-dir", required=True)
    ap.add_argument("--only", nargs="*")
    ap.add_argument(
        "--objects",
        default="{}",
        help="JSON {object type: existing object path} overriding OBJECTS",
    )
    a = ap.parse_args()
    OBJECTS.update(json.loads(a.objects))
    with open(a.grammar) as _json_stream:
        grammar = json.load(_json_stream)["commands"]
    macros = {}
    with open(a.macros) as _file_stream:
        for line in _file_stream:
            f = line.rstrip("\n").split("\t")
            macros[f[0]] = {
                "base": f[1] if len(f) > 1 else "",
                "check": f[2] if len(f) > 2 else "",
                "obj": f[3] if len(f) > 3 else "",
            }
    with open(f"{a.matrix_dir}/21.1-event-matrix.json") as _json_stream:
        evm = json.load(_json_stream)
    with open(f"{a.matrix_dir}/21.1-subcommand-event-matrix.json") as _json_stream:
        subm = json.load(_json_stream)
    plan = []
    for cmd in sorted(a.only or grammar):
        for fi, form in enumerate(grammar[cmd]["forms"]):
            for c in cases(cmd, form["signature"], macros):
                ev = valid_event(cmd, c["args"], evm, subm)
                plan.append(
                    {
                        "command": cmd,
                        "form": fi,
                        "signature_words": len(form["signature"].split()),
                        **c,
                        "event": ev,
                        "call": " ".join([cmd] + [tcl_word(w) for w in c["args"]]),
                    }
                )
    setup = (
        "ltm pool /Common/bnc_apool {\n members { 192.168.9.80:19913 { address 192.168.9.80 } }\n monitor none\n}\n"
        "ltm data-group internal /Common/bnc_adg {\n type string\n records { a { data b } }\n}\n"
    )
    lab.require_absent(
        ("ltm pool", "/Common/bnc_apool"),
        ("ltm data-group internal", "/Common/bnc_adg"),
    )
    rc, out = lab.load(setup)
    assert rc == 0, out
    by_ev = {}
    for i, p in enumerate(plan):
        by_ev.setdefault(p["event"] or "RULE_INIT", []).append(i)
    for ev, idx in by_ev.items():
        for k in range(0, len(idx), 400):
            chunk = idx[k : k + 400]
            res = loader(ev, [plan[i]["call"] for i in chunk])
            for i, r in zip(chunk, res):
                plan[i]["loader"] = r
            print(
                f"{ev}: {min(k + 400, len(idx))}/{len(idx)}",
                file=sys.stderr,
                flush=True,
            )
    lab.delete(
        ("ltm pool", "/Common/bnc_apool"),
        ("ltm data-group internal", "/Common/bnc_adg"),
    )
    json.dump({"objects": OBJECTS, "cases": plan}, sys.stdout)
    return 0


if __name__ == "__main__" and len(sys.argv) > 1 and sys.argv[1] == "all":
    raise SystemExit(main_all())


# ---------------------------------------------------------------- all commands, runtime layer

V = "192.168.9.24"
HTTP_TRAFFIC = (
    f"curl -sS -m5 -o /dev/null -H 'Host: bq.example' -H 'Cookie: bqc=c1; $Version=1' "
    f"-H 'X-Bq: v1' 'http://{V}:19912/a/b.html?x=1&y=2'"
)
# event -> (profiles, traffic, pool, extra conf)
SETUPS = {
    "HTTP_REQUEST": ("tcp {} http {}", HTTP_TRAFFIC, True),
    "HTTP_RESPONSE": ("tcp {} http {}", HTTP_TRAFFIC, True),
    "CLIENT_ACCEPTED": ("tcp {} http {}", HTTP_TRAFFIC, True),
    "SERVER_CONNECTED": ("tcp {} http {}", HTTP_TRAFFIC, True),
    "RULE_INIT": (None, None, False),
    "DNS_REQUEST": (
        "udp {} dns {}",
        f"dig +time=2 +tries=1 @{V} -p 19912 bq.example A >/dev/null; true",
        False,
    ),
}


# module passes: name -> (namespaces, events in preference order, profiles, vs_extra, traffic)
MODULES = {
    "apm": (
        (
            "ACCESS",
            "ACCESS2",
            "AAA",
            "ACL",
            "ECA",
            "NTLM",
            "VDI",
            "WEBSSO",
            "PROFILE::access",
        ),
        (
            "ACCESS_ACL_ALLOWED",
            "ACCESS_SESSION_STARTED",
            "ACCESS_POLICY_COMPLETED",
            "HTTP_REQUEST",
        ),
        # APM session cookies are `secure`, so the client must use HTTPS and keep them across the /my.policy redirect
        "tcp {} clientssl { context clientside } http {} /Common/bnc_ap {}",
        "",
        (
            "rm -f /tmp/bnc_jar; curl -sSk -m8 -L -c /tmp/bnc_jar -b /tmp/bnc_jar -o /dev/null -H 'X-Bq: v1' "
            "'https://192.168.9.24:19912/a/b.html?x=1&y=2'; rm -f /tmp/bnc_jar"
        ),
    ),
    "asm": (
        ("ASM", "BOTDEFENSE", "ANTIFRAUD", "DOSL7"),
        ("ASM_REQUEST_DONE", "ASM_REQUEST_VIOLATION", "HTTP_REQUEST"),
        "tcp {} http {} /Common/websecurity {}",
        " policies { /Common/bnc_asm_ltm { } }\n",
        HTTP_TRAFFIC,
    ),
    # AFM with CGNAT: FLOW_INIT fires per flow; LSN/PCP commands need an LSN pool as the source translation
    "afm": (
        (
            "ACL",
            "PROTOCOL_INSPECTION",
            "LSN",
            "PCP",
            "DSLITE",
            "FLOW",
            "IP::intelligence",
            "IP::reputation",
        ),
        ("FLOW_INIT", "CLIENT_ACCEPTED", "HTTP_REQUEST"),
        "tcp {} http {}",
        " source-address-translation { type lsn pool /Common/bnc_lsn_pool }\n",
        HTTP_TRAFFIC,
    ),
}


_BATCH = [0]


def tmm_crash_count() -> int:
    """Crash dumps TMM has written to /var/log/tmm. (The `tmm` process is a wrapper whose pid survives a crash; the
    real data-plane process `tmm.0` restarts underneath it, so compare crash dumps, not pids.)"""
    out = lab.bigip(
        "cat /var/log/tmm /var/log/tmm.1 2>/dev/null | grep -c 'Crash dump - Start'"
    ).stdout.strip()
    return int(out or 0)


def runtime_batch(
    event: str, calls: list[str], tag: str | None = None, setup: tuple | None = None
) -> tuple[list, dict]:
    _BATCH[0] += 1
    tag = (
        tag or f"BNCar{_BATCH[0]:05d}"
    )  # unique per batch: late lines from an earlier rule cannot be mixed in
    profiles, traffic, pool = setup[:3] if setup else SETUPS[event]
    vs_extra = setup[3] if setup and len(setup) > 3 else ""
    lines = [f"when {event} {{"]
    if event == "RULE_INIT":
        lines.append("  if {[TMM::cmp_unit] != 0} { return }")
    lines.append("  set bq_o {}")
    for i, c in enumerate(calls):
        lines.append(
            f"  set bq_c {{{c}}}; set bq_rc [catch {{eval $bq_c}} bq_r]; regsub -all {{[\\r\\n|]+}} $bq_r {{ / }} bq_r"
        )
        lines.append(f'  lappend bq_o "{i}~$bq_rc~[string range $bq_r 0 160]"')
        if len(calls) <= 8 or (i + 1) % 4 == 0 or i == len(calls) - 1:
            lines.append(f'  log local0. "{tag}|[join $bq_o ^]|end"; set bq_o {{}}')
    lines.append("}")
    body = "\n".join(lines)
    before = tmm_crash_count()
    if event == "RULE_INIT":
        r = lab.run_case(
            {"/Common/bnc_rar": body}, [], tag, pool=False, attach=False, wait=4
        )
    else:
        if event == "DNS_REQUEST":
            r = lab.run_case(
                {"/Common/bnc_rar": body},
                [traffic],
                tag,
                profiles=profiles,
                pool=False,
                wait=4,
            )
        else:
            r = lab.run_case(
                {"/Common/bnc_rar": body},
                [traffic],
                tag,
                profiles=profiles,
                pool=pool,
                wait=4,
                vs_extra=vs_extra,
            )
    after = tmm_crash_count()
    out = [None] * len(calls)
    for l in r.get("log", []):
        l = l[l.find(tag + "|") :]
        if not l.endswith("|end"):
            continue
        for item in l[len(tag) + 1 : -4].split("^"):
            p = item.split("~", 2)
            if (
                len(p) == 3
                and p[0].isdigit()
                and int(p[0]) < len(out)
                and p[1].lstrip("-").isdigit()
            ):
                out[int(p[0])] = {"rc": int(p[1]), "result": p[2]}
    meta = {
        "load": [x["rc"] for x in r.get("load", [])],
        "load_out": [x["out"][-300:] for x in r.get("load", []) if x["rc"]],
        "crashed": before != after,
        "errors": r.get("errors", [])[:3],
    }
    return out, meta


def main_runtime() -> int:
    """argspec.py runtime LOADER_JSON [--events E ...] [--chunk N] > out.json"""
    ap = argparse.ArgumentParser()
    ap.add_argument("mode")
    ap.add_argument("loader_json")
    ap.add_argument("--events", nargs="*", default=list(SETUPS))
    ap.add_argument("--chunk", type=int, default=48)
    ap.add_argument("--only", nargs="*")
    ap.add_argument(
        "--out",
        help="write results here after every batch (checkpoint) instead of stdout at the end",
    )
    ap.add_argument(
        "--redo-no-result",
        action="store_true",
        help="rerun, one call per rule, every case recorded as "
        "'no result' or 'crashed' (to tell crashes from calls that end the event)",
    )
    ap.add_argument(
        "--missing",
        action="store_true",
        help="only cases with no runtime result yet; a crashed batch is "
        "rerun one call per rule and each crashing call is recorded as such",
    )
    a = ap.parse_args()
    with open(a.loader_json) as _json_stream:
        d = json.load(_json_stream)
    cases = d["cases"]
    old_batches = d.get("batches", [])
    setup = (
        "ltm pool /Common/bnc_apool {\n members { 192.168.9.80:19913 { address 192.168.9.80 } }\n monitor none\n}\n"
        "ltm data-group internal /Common/bnc_adg {\n type string\n records { a { data b } }\n}\n"
    )
    lab.require_absent(
        ("ltm pool", "/Common/bnc_apool"),
        ("ltm data-group internal", "/Common/bnc_adg"),
    )
    lab.ensure_backend()
    rc, out = lab.load(setup)
    assert rc == 0, out
    batches = []
    try:
        for ev in a.events:
            idx = [
                i
                for i, c in enumerate(cases)
                if (c.get("event") or "RULE_INIT") == ev
                and (not a.only or c["command"] in a.only)
                and not (a.missing and c.get("runtime"))
                and (
                    not a.redo_no_result
                    or (c.get("runtime") and c["runtime"].get("rc") is None)
                )
            ]
            if a.redo_no_result:
                for i in idx:
                    cases[i].pop("runtime", None)
            queue = [idx[k : k + a.chunk] for k in range(0, len(idx), a.chunk)]
            done = 0
            while queue:
                chunk = queue.pop(0)
                res, meta = runtime_batch(ev, [cases[i]["call"] for i in chunk])
                for i, r in zip(chunk, res):
                    if r is not None:
                        cases[i]["runtime"] = r
                batches.append({"event": ev, "cases": chunk, **meta})
                if meta["crashed"]:
                    time.sleep(75)
                    if len(chunk) == 1:
                        cases[chunk[0]]["runtime"] = {
                            "rc": None,
                            "result": "TMM crashed (restarted) running this call",
                        }
                    elif a.missing:
                        queue = [
                            [i] for i in chunk if not cases[i].get("runtime")
                        ] + queue
                        continue
                elif a.redo_no_result:
                    for i in chunk:
                        if not cases[i].get("runtime"):
                            cases[i]["runtime"] = {
                                "rc": None,
                                "result": "no result: the event did not log after this "
                                "call (it parked, suspended or ended the event); TMM did not crash",
                            }
                elif a.missing:
                    got = [bool(cases[i].get("runtime")) for i in chunk]
                    if not all(got):
                        j = got.index(False)
                        if not any(got[j:]):
                            # results stop at j: call j ended or parked the event; the rest never ran
                            cases[chunk[j]]["runtime"] = {
                                "rc": None,
                                "result": "no result: the event did not log after "
                                "this call (it parked, suspended or ended the event)",
                            }
                            if chunk[j + 1 :]:
                                queue = [chunk[j + 1 :]] + queue
                        else:
                            queue = [
                                [i] for i in chunk if not cases[i].get("runtime")
                            ] + queue
                done += len(chunk)
                print(
                    f"{ev}: {done}/{len(idx)} chunk={len(chunk)} crashed={meta['crashed']} load={meta['load']}",
                    file=sys.stderr,
                    flush=True,
                )
                if a.out:
                    with open(a.out + ".tmp", "w") as fh:
                        json.dump(
                            {"cases": cases, "batches": old_batches + batches}, fh
                        )
                    import os

                    os.replace(a.out + ".tmp", a.out)
    finally:
        lab.delete(
            ("ltm pool", "/Common/bnc_apool"),
            ("ltm data-group internal", "/Common/bnc_adg"),
        )
    if a.out:
        with open(a.out, "w") as fh:
            json.dump({"cases": cases, "batches": old_batches + batches}, fh)
    else:
        json.dump({"cases": cases, "batches": old_batches + batches}, sys.stdout)
    return 0


if __name__ == "__main__" and len(sys.argv) > 1 and sys.argv[1] == "runtime":
    raise SystemExit(main_runtime())


# ---------------------------------------------------------------- refine failing minimal calls from loader feedback


def form_events(grammar: dict, cmd: str, form: int) -> list[str]:
    cons = " ".join(grammar[cmd]["forms"][form]["constraints"])
    m = re.search(r"jet_checkEvent \{\{allow ([^}]*)\}", cons)
    return [e for e in (m.group(1).split() if m else []) if e != "ALL"]


def refine_args(args: list[str], msg: str, macros: dict, cmd: str) -> list[str] | None:
    m = re.search(r"expected argument spec is \((.*)\)\"?", msg) or re.search(
        r"expected (?:syntax|argument) spec: ?\(?([^\"]*?)\)?\s*\"?$", msg
    )
    if not m:
        return None
    alts = [a.strip("()? ") for a in enum_alts("(" + m.group(1) + ")")]
    alts = [a for a in alts if a]
    if not alts:
        return None
    pick = next((a for a in alts if a.startswith("-")), alts[0])
    if re.fullmatch(r"[A-Z][A-Z0-9_]*", pick):
        pick = value_for(pick, cmd, macros)[0]
    bad = re.search(r"invalid argument:? '?([^';]*)'?;", msg)
    if bad and bad.group(1) and bad.group(1) in args:
        i = args.index(bad.group(1))
        return args[:i] + [pick] + args[i + 1 :]
    extra = [pick] if not pick.startswith("-") else [pick, "abc"]
    return args + extra


def main_refine() -> int:
    """argspec.py refine LOADER_JSON --grammar G --macros M [--objects JSON] > refined.json"""
    ap = argparse.ArgumentParser()
    ap.add_argument("mode")
    ap.add_argument("loader_json")
    ap.add_argument("--grammar", required=True)
    ap.add_argument("--macros", required=True)
    ap.add_argument("--objects", default="{}")
    a = ap.parse_args()
    OBJECTS.update(json.loads(a.objects))
    with open(a.grammar) as _json_stream:
        grammar = json.load(_json_stream)["commands"]
    macros = {}
    with open(a.macros) as _file_stream:
        for line in _file_stream:
            f = line.rstrip("\n").split("\t")
            macros[f[0]] = {
                "base": f[1] if len(f) > 1 else "",
                "check": f[2] if len(f) > 2 else "",
                "obj": f[3] if len(f) > 3 else "",
            }
    with open(a.loader_json) as _json_stream:
        d = json.load(_json_stream)
    cases = d["cases"]
    todo = [
        i
        for i, c in enumerate(cases)
        if c["label"] == "minimal" and c["loader"]["verdict"] == "error"
    ]
    setup = (
        "ltm pool /Common/bnc_apool {\n members { 192.168.9.80:19913 { address 192.168.9.80 } }\n monitor none\n}\n"
        "ltm data-group internal /Common/bnc_adg {\n type string\n records { a { data b } }\n}\n"
    )
    lab.require_absent(
        ("ltm pool", "/Common/bnc_apool"),
        ("ltm data-group internal", "/Common/bnc_adg"),
    )
    rc, out = lab.load(setup)
    assert rc == 0, out
    try:
        for rnd in range(3):
            trial = []
            for i in todo:
                c = cases[i]
                msg = (c["loader"]["messages"] or [""])[-1]
                args, ev = list(c["args"]), c.get("event")
                if "not valid in" in msg:
                    evs = form_events(grammar, c["command"], c["form"])
                    ev = next((e for e in evs if e != c.get("event")), ev)
                else:
                    new = refine_args(args, msg, macros, c["command"])
                    if new is None:
                        continue
                    args = new
                trial.append((i, ev, args))
            if not trial:
                break
            by_ev = {}
            for i, ev, args in trial:
                by_ev.setdefault(ev or "RULE_INIT", []).append((i, args))
            for ev, items in by_ev.items():
                calls = [
                    " ".join([cases[i]["command"]] + [tcl_word(w) for w in args])
                    for i, args in items
                ]
                res = loader(ev, calls)
                for (i, args), call, r in zip(items, calls, res):
                    if (
                        r
                        and r["verdict"] != "error"
                        or (r and r["messages"] != cases[i]["loader"]["messages"])
                    ):
                        cases[i].setdefault("refined_from", cases[i]["call"])
                        cases[i].update(
                            args=args, call=call, event=ev, loader=r, label="minimal"
                        )
            todo = [i for i in todo if cases[i]["loader"]["verdict"] == "error"]
            print(
                f"round {rnd}: {len(todo)} minimal calls still refused",
                file=sys.stderr,
                flush=True,
            )
    finally:
        lab.delete(
            ("ltm pool", "/Common/bnc_apool"),
            ("ltm data-group internal", "/Common/bnc_adg"),
        )
    json.dump(d, sys.stdout)
    return 0


if __name__ == "__main__" and len(sys.argv) > 1 and sys.argv[1] == "refine":
    raise SystemExit(main_refine())


# ---------------------------------------------------------------- second refinement: event search, class attributes


def class_attributes(flat_schema: str) -> dict[str, list[str]]:
    """MCP class -> attribute names, from the decoded tmsh schema (bigip-extract sources/flatten_clischema.py)."""
    with open(flat_schema) as _json_stream:
        f = json.load(_json_stream)
    out = {}
    for r in f.values():
        cls = r["props"].get("schemaComponent")
        if cls:
            out.setdefault(cls, []).extend(
                p["props"]["attribute"]
                for p in r["properties"].values()
                if "attribute" in p["props"]
            )
    return out


def main_refine2() -> int:
    """argspec.py refine2 LOADER_JSON --events-doc EVENTSET_MD --flat-schema FLAT_JSON [--objects JSON] > out.json"""
    ap = argparse.ArgumentParser()
    ap.add_argument("mode")
    ap.add_argument("loader_json")
    ap.add_argument("--events-doc", required=True)
    ap.add_argument("--flat-schema", required=True)
    ap.add_argument("--objects", default="{}")
    a = ap.parse_args()
    objs = json.loads(a.objects)
    with open(a.events_doc) as _file_stream:
        ev_doc = _file_stream.read()
    events = ev_doc.split("Accepted:")[1].split("```text")[1].split("```")[0].split()
    attrs = class_attributes(a.flat_schema)
    with open(a.loader_json) as _json_stream:
        d = json.load(_json_stream)
    cases = d["cases"]
    bad = [
        i
        for i, c in enumerate(cases)
        if c["label"] == "minimal" and c["loader"]["verdict"] == "error"
    ]
    # value fixes from the message
    for i in bad:
        c = cases[i]
        msg = " ".join(c["loader"]["messages"])
        args = list(c["args"])
        m = re.search(r"Invalid class attribute, (\w+): (\S+?)\"", msg)
        if m and attrs.get(m.group(1)):
            args = [attrs[m.group(1)][0] if w == m.group(2) else w for w in args]
        m = re.search(r"invalid IP address:(\S+?)\"", msg)
        if m:
            args = ["10.1.2.3" if w == m.group(1) else w for w in args]
        m = re.search(r"Invalid protocol:(\S+?);", msg)
        if m:
            args = ["6" if w == m.group(1) else w for w in args]
        for typ, path in objs.items():
            args = [path if w == f"/Common/bnc_{typ}" else w for w in args]
        c["try_args"] = args
    # event search: each failing call in every accepted event, 12 calls per rule, first clean event wins
    found = {}
    calls = {
        i: " ".join([cases[i]["command"]] + [tcl_word(w) for w in cases[i]["try_args"]])
        for i in bad
    }
    setup = (
        "ltm pool /Common/bnc_apool {\n members { 192.168.9.80:19913 { address 192.168.9.80 } }\n monitor none\n}\n"
        "ltm data-group internal /Common/bnc_adg {\n type string\n records { a { data b } }\n}\n"
        "net bwc policy /Common/bnc_bwcpolicy {\n max-rate 10mbps\n}\n"
    )
    lab.require_absent(
        ("ltm pool", "/Common/bnc_apool"),
        ("ltm data-group internal", "/Common/bnc_adg"),
        ("net bwc policy", "/Common/bnc_bwcpolicy"),
    )
    rc, out = lab.load(setup)
    assert rc == 0, out
    try:
        for ev in events:
            todo = [i for i in bad if i not in found]
            if not todo:
                break
            jobs = [todo[k : k + 12] for k in range(0, len(todo), 12)]
            files, lines = {}, []
            for n, job in enumerate(jobs):
                body = "\n".join(f"    {calls[i]}" for i in job)
                files[f"j{n}.conf"] = (
                    f"ltm rule /Common/bnc_ras {{\nwhen {ev} {{\n  if {{0}} {{\n{body}\n  }}\n}}\n}}\n"
                )
                lines.append(
                    f'run util bash -c "echo ===J {n}"\nload sys config merge file /var/tmp/bnc_ras/j{n}.conf verify'
                )
            buf = io.BytesIO()
            with tarfile.open(fileobj=buf, mode="w") as t:
                for name, txt in list(files.items()) + [
                    ("batch.tmsh", "\n".join(lines) + "\n")
                ]:
                    dd = txt.encode()
                    ti = tarfile.TarInfo(name)
                    ti.size, ti.mtime = len(dd), 1700000000
                    t.addfile(ti, io.BytesIO(dd))
            subprocess.run(
                [
                    *lab.SSH,
                    lab.BIGIP,
                    "rm -rf /var/tmp/bnc_ras && mkdir -p /var/tmp/bnc_ras && tar -C /var/tmp/bnc_ras -xf -",
                ],
                input=buf.getvalue(),
                check=True,
            )
            r = lab.bigip(
                "cd /var/tmp/bnc_ras && tmsh -q < batch.tmsh 2>&1; rm -rf /var/tmp/bnc_ras",
                timeout=3600,
            ).stdout
            parts = re.split(r"^===J (\d+)$", r, flags=re.MULTILINE)
            for k in range(1, len(parts) - 1, 2):
                job = jobs[int(parts[k])]
                m = parts[k + 1]
                if len(m) > 900 and len(job) > 1:
                    continue  # message cut by mcpd; these calls are retried in the next event
                errs = {
                    int(ln) - 3
                    for ln, kind in re.findall(r"bnc_ras:(\d+): (error|warning)", m)
                }
                cfg_error = "Unexpected Error" in m and not errs
                if cfg_error:
                    continue
                for pos, i in enumerate(job):
                    if pos not in errs:
                        found[i] = ev
            print(f"{ev}: {len(found)}/{len(bad)}", file=sys.stderr, flush=True)
        # confirm each found (event, call) one per rule
        by_ev = {}
        for i, ev in found.items():
            by_ev.setdefault(ev, []).append(i)
        for ev, idx in by_ev.items():
            res = loader(ev, [calls[i] for i in idx])
            for i, r in zip(idx, res):
                if r and r["verdict"] != "error":
                    cases[i].setdefault("refined_from", cases[i]["call"])
                    cases[i].update(
                        args=cases[i]["try_args"], call=calls[i], event=ev, loader=r
                    )
    finally:
        lab.delete(
            ("ltm pool", "/Common/bnc_apool"),
            ("ltm data-group internal", "/Common/bnc_adg"),
            ("net bwc policy", "/Common/bnc_bwcpolicy"),
        )
    for c in cases:
        c.pop("try_args", None)
    left = sum(
        1
        for c in cases
        if c["label"] == "minimal" and c["loader"]["verdict"] == "error"
    )
    print(f"minimal calls still refused: {left}", file=sys.stderr)
    json.dump(d, sys.stdout)
    return 0


if __name__ == "__main__" and len(sys.argv) > 1 and sys.argv[1] == "refine2":
    raise SystemExit(main_refine2())


def module_of(cmd: str, namespaces) -> bool:
    return any(cmd == n or cmd.startswith(n + "::") for n in namespaces)


def main_module() -> int:
    """argspec.py module NAME LOADER_OR_RUNTIME_JSON --grammar G [--chunk N] > out.json: the module's commands rerun in
    its own events and set-up; results go under `runtime_module` with the event used."""
    ap = argparse.ArgumentParser()
    ap.add_argument("mode")
    ap.add_argument("name")
    ap.add_argument("in_json")
    ap.add_argument("--grammar", required=True)
    ap.add_argument("--chunk", type=int, default=6)
    a = ap.parse_args()
    namespaces, events, profiles, vs_extra, traffic = MODULES[a.name]
    with open(a.grammar) as _json_stream:
        grammar = json.load(_json_stream)["commands"]
    with open(a.in_json) as _json_stream:
        d = json.load(_json_stream)
    cases = d["cases"]
    mine = [i for i, c in enumerate(cases) if module_of(c["command"], namespaces)]
    plan = {}
    for i in mine:
        c = cases[i]
        allowed = form_events(grammar, c["command"], c["form"])
        ev = next((e for e in events if not allowed or e in allowed), events[0])
        plan.setdefault(ev, []).append(i)
    setup_conf = (
        "ltm pool /Common/bnc_apool {\n members { 192.168.9.80:19913 { address 192.168.9.80 } }\n monitor none\n}\n"
        "ltm data-group internal /Common/bnc_adg {\n type string\n records { a { data b } }\n}\n"
    )
    lab.require_absent(
        ("ltm pool", "/Common/bnc_apool"),
        ("ltm data-group internal", "/Common/bnc_adg"),
    )
    lab.ensure_backend()
    rc, out = lab.load(setup_conf)
    assert rc == 0, out
    batches = []
    try:
        for ev, idx in plan.items():
            queue = [idx[k : k + a.chunk] for k in range(0, len(idx), a.chunk)]
            while queue:
                chunk = queue.pop(0)
                res, meta = runtime_batch(
                    ev,
                    [cases[i]["call"] for i in chunk],
                    setup=(profiles, traffic, True, vs_extra),
                )
                for i, r in zip(chunk, res):
                    if r is not None:
                        cases[i]["runtime_module"] = {
                            **r,
                            "event": ev,
                            "module": a.name,
                        }
                batches.append({"event": ev, "module": a.name, "cases": chunk, **meta})
                if meta["crashed"]:
                    time.sleep(75)
                    if len(chunk) == 1:
                        cases[chunk[0]]["runtime_module"] = {
                            "rc": None,
                            "event": ev,
                            "module": a.name,
                            "result": "TMM crashed (restarted) running this call",
                        }
                        continue
                if len(chunk) > 1:
                    queue = [
                        [i] for i in chunk if not cases[i].get("runtime_module")
                    ] + queue
                elif not cases[chunk[0]].get("runtime_module"):
                    cases[chunk[0]]["runtime_module"] = {
                        "rc": None,
                        "event": ev,
                        "module": a.name,
                        "result": "no result: the event did not log after this call (or did not fire)",
                    }
                print(
                    f"{a.name} {ev}: chunk={len(chunk)} crashed={meta['crashed']} load={meta['load']} {meta['load_out'][:1]}",
                    file=sys.stderr,
                    flush=True,
                )
    finally:
        lab.delete(
            ("ltm pool", "/Common/bnc_apool"),
            ("ltm data-group internal", "/Common/bnc_adg"),
        )
    d.setdefault("batches", []).extend(batches)
    json.dump(d, sys.stdout)
    return 0


if __name__ == "__main__" and len(sys.argv) > 1 and sys.argv[1] == "module":
    raise SystemExit(main_module())
