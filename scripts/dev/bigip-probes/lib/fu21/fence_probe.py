# SPDX-License-Identifier: AGPL-3.0-or-later
"""FENCE-1: qualify cooperative transaction fencing over iControl REST.

Every step after setup runs through the management listener as disposable
local users (see ``rest_api_roles.make_user``). Root over ssh/tmsh only sets
up the protected rule, proves absence and tears down.

  A  concurrency   two independent clients read the same rule revision, queue
                   the same fence creation followed by different rule writes,
                   and commit at the same instant (5 trials)
  B  rollback      fence + valid rule write + a later failing command; then the
                   same transaction without the failing command
  C  epoch         a lifecycle marker touched by every create and delete gives
                   an absence epoch; create, delete, stale re-create, fresh
                   concurrent re-create, and the hazard when a fence is retired
  D  disconnect    the commit request is sent and the client disconnects before
                   the response; a new session reconciles from readbacks
  E  roles         begin, queue, commit and discard per role, with the fence
                   kind (ltm data-group internal) and a rule-source PATCH
  F  HA            inventory of failover/sync groups (standalone lab)

Fence names follow ``rust/tcl-bigip-rest/src/lifecycle/fence.rs``: SHA-256 of
the JSON array ["tcl-lsp-cooperative-fence-v1", object, state, revision],
base64url without padding. The probe prefix replaces ``tcl_lsp_fence_`` so
teardown can find every fence.
"""

from __future__ import annotations

import base64
import hashlib
import http.client
import json
import ssl
import threading
import time

import rest_api_roles as rr
from lab import PREFIX, Run, write_conf

CASE = "FENCE-1"
N = PREFIX + "fence_"
RULE = f"{N}rule"  # protected object, present
NEW = f"{N}new"  # object created/deleted for the epoch test
BAD = f"{N}bad"  # failing command target
FENCE_KIND = "/mgmt/tm/ltm/data-group/internal"
RULES = "/mgmt/tm/ltm/rule"
MGMT_HOST, MGMT_PORT = "192.168.9.24", 8443


def tilde(name: str) -> str:
    return "~Common~" + name


def fence_name(obj: str, state: str, revision: str) -> str:
    ident = json.dumps(
        ["tcl-lsp-cooperative-fence-v1", obj, state, revision], separators=(",", ":")
    )
    return (
        N
        + "f_"
        + base64.urlsafe_b64encode(hashlib.sha256(ident.encode()).digest())
        .decode()
        .rstrip("=")
    )


def marker_name(obj: str) -> str:
    return N + "epoch_" + hashlib.sha256(obj.encode()).hexdigest()[:16]


def src(tag: str) -> str:
    return f'when HTTP_REQUEST {{\n    set fence_lab "{tag}"\n}}'


class Rest(rr.Rest):
    """``rr.Rest`` plus a transaction header."""

    txn: str = ""

    def call(
        self,
        method,
        path,
        body=None,
        auth="token",
        show=1500,
        note="",
        learn_token=False,
        txn="",
    ):
        if not txn:
            return super().call(method, path, body, auth, show, note, learn_token)
        import urllib.request

        orig = urllib.request.Request

        def req(*a, **kw):
            r = orig(*a, **kw)
            r.add_header("X-F5-REST-Coordination-Id", txn)
            return r

        urllib.request.Request = req
        try:
            return super().call(
                method,
                path,
                body,
                auth,
                show,
                f"txn {txn}" + (f"; {note}" if note else ""),
                learn_token,
            )
        finally:
            urllib.request.Request = orig


def user(run: Run, code: str, role: str) -> Rest:
    base = rr.make_user(run, code, role)
    r = Rest(run, base.user, code)
    r.password, r.secrets = base.password, base.secrets
    rr.auth(r)
    return r


# transaction helpers ---------------------------------------------------------------
def begin(r: Rest) -> str:
    st, p = r.call("POST", "/mgmt/tm/transaction", {}, note="begin")
    return str(p.get("transId", "")) if st == 200 and isinstance(p, dict) else ""


def commit(r: Rest, t: str, note: str = "commit") -> tuple[int, dict | str]:
    return r.call(
        "PATCH", f"/mgmt/tm/transaction/{t}", {"state": "VALIDATING"}, note=note
    )


def terminal(r: Rest, t: str) -> str:
    st, p = r.call("GET", f"/mgmt/tm/transaction/{t}", note="terminal state")
    return p.get("state", f"HTTP {st}") if isinstance(p, dict) else f"HTTP {st}"


def commands(r: Rest, t: str) -> list[tuple[int, str, str]]:
    _st, p = r.call(
        "GET",
        f"/mgmt/tm/transaction/{t}/commands",
        show=600,
        note="queue acknowledgements",
    )
    items = p.get("items", []) if isinstance(p, dict) else []
    acks = [
        (i.get("evalOrder"), i.get("method"), i.get("uri", "").rsplit("/", 1)[-1])
        for i in items
    ]
    r.run.w(f"  queue order: {acks}")
    return acks


def fence_create(r: Rest, t: str, name: str) -> tuple[int, dict | str]:
    return r.call(
        "POST",
        FENCE_KIND,
        {"name": name, "partition": "Common", "type": "string"},
        txn=t,
        note="queue fence creation",
    )


def rule_get(r: Rest, name: str) -> tuple[int, str, int]:
    st, p = r.call("GET", f"{RULES}/{tilde(name)}", show=400, note="readback")
    if st == 200 and isinstance(p, dict):
        return st, p.get("apiAnonymous", ""), int(p.get("generation", 0))
    return st, "", 0


def dg_get(r: Rest, name: str) -> tuple[int, int, str]:
    st, p = r.call("GET", f"{FENCE_KIND}/{tilde(name)}", show=300, note="readback")
    if st == 200 and isinstance(p, dict):
        return st, int(p.get("generation", 0)), p.get("description", "")
    return st, 0, ""


def root_absent(run: Run, kind: str, name: str) -> bool:
    gone = not run.exists(kind, name)
    run.w(f"root tmsh: {kind} {name} {'absent' if gone else 'PRESENT'}")
    return gone


def own(run: Run, kind: str, name: str) -> None:
    if (kind, name) not in run.owned:
        run.owned.append((kind, name))


# A ---------------------------------------------------------------------------------
def step_a(run: Run, a: Rest, b: Rest, trials: int = 5) -> None:
    run.section("A: duplicate fence rejection with concurrent independent commits")
    for i in range(1, trials + 1):
        run.section(f"A trial {i}")
        _, _, ga = rule_get(a, RULE)
        _, _, gb = rule_get(b, RULE)
        run.w(f"baseline revisions: A={ga} B={gb}")
        fa, fb = (
            fence_name(f"/Common/{RULE}", "present", str(ga)),
            fence_name(f"/Common/{RULE}", "present", str(gb)),
        )
        own(run, "ltm data-group internal", fa)
        run.w(f"derived fences equal: {fa == fb}  ({fa})")
        ta, tb = begin(a), begin(b)
        for r, t, f, tag in ((a, ta, fa, "A"), (b, tb, fb, "B")):
            fence_create(r, t, f)
            r.call(
                "PATCH",
                f"{RULES}/{tilde(RULE)}",
                {"apiAnonymous": src(f"trial {i} writer {tag}")},
                txn=t,
                note="queue protected write",
            )
            commands(r, t)
        res: dict[str, tuple] = {}
        gate = threading.Barrier(2)

        def go(r, t, tag, barrier, receipts):
            barrier.wait()
            t0 = time.time()
            receipts[tag] = (commit(r, t, note=f"concurrent commit {tag}"), t0)

        th = [
            threading.Thread(target=go, args=(*args, gate, res))
            for args in ((a, ta, "A"), (b, tb, "B"))
        ]
        [x.start() for x in th]
        [x.join() for x in th]
        run.w(f"commit release skew: {abs(res['A'][1] - res['B'][1]) * 1000:.1f} ms")
        sa, sb = terminal(a, ta), terminal(b, tb)
        _, body, g = rule_get(a, RULE)
        fst, fgen, _ = dg_get(b, fa)
        winner = "A" if "writer A" in body else "B" if "writer B" in body else "none"
        run.w(
            f"RESULT A trial {i}: A={sa} B={sb}; rule source from writer {winner}; generation {g}; "
            f"fence HTTP {fst} generation {fgen}"
        )


# B ---------------------------------------------------------------------------------
def step_b(run: Run, r: Rest) -> None:
    run.section("B: atomic rollback when a later command fails")
    _st, before, g0 = rule_get(r, RULE)
    f = fence_name(f"/Common/{RULE}", "present", str(g0))
    own(run, "ltm data-group internal", f)
    own(run, "ltm rule", BAD)
    root_absent(run, "ltm data-group internal", f)
    root_absent(run, "ltm rule", BAD)
    t = begin(r)
    fence_create(r, t, f)
    r.call(
        "PATCH",
        f"{RULES}/{tilde(RULE)}",
        {"apiAnonymous": src("rollback candidate")},
        txn=t,
        note="queue valid protected write",
    )
    r.call(
        "POST",
        RULES,
        {
            "name": BAD,
            "partition": "Common",
            "apiAnonymous": "when HTTP_REQUEST {\n    if {",
        },
        txn=t,
        note="queue failing command: rule with an unbalanced brace",
    )
    commands(r, t)
    commit(r, t)
    state = terminal(r, t)
    _, after, g1 = rule_get(r, RULE)
    fst, _, _ = dg_get(r, f)
    bst, _, _ = rule_get(r, BAD)
    run.w(
        f"RESULT B failure: state={state}; rule unchanged={after == before} (generation {g0} -> {g1}); "
        f"fence HTTP {fst}; failing rule HTTP {bst}"
    )
    root_absent(run, "ltm data-group internal", f)
    root_absent(run, "ltm rule", BAD)
    run.section("B: success case retains the fence")
    t = begin(r)
    fence_create(r, t, f)
    r.call(
        "PATCH",
        f"{RULES}/{tilde(RULE)}",
        {"apiAnonymous": src("success with fence")},
        txn=t,
        note="queue protected write",
    )
    commands(r, t)
    commit(r, t)
    state = terminal(r, t)
    _, after, g2 = rule_get(r, RULE)
    fst, fgen, _ = dg_get(r, f)
    run.w(
        f"RESULT B success: state={state}; rule changed={'success with fence' in after} (generation {g2}); "
        f"fence HTTP {fst} generation {fgen}"
    )


# C ---------------------------------------------------------------------------------
def lifecycle(
    r: Rest, label: str, fence: str, marker_op: str, marker: str, op: tuple, note: str
) -> str:
    """One fenced lifecycle transaction: fence, marker touch, then the change."""
    run = r.run
    own(run, "ltm data-group internal", fence)
    t = begin(r)
    fence_create(r, t, fence)
    if marker_op == "create":
        r.call(
            "POST",
            FENCE_KIND,
            {
                "name": marker,
                "partition": "Common",
                "type": "string",
                "description": label,
            },
            txn=t,
            note="queue marker creation (first lifecycle)",
        )
    else:
        r.call(
            "PATCH",
            f"{FENCE_KIND}/{tilde(marker)}",
            {"description": label},
            txn=t,
            note="queue marker touch",
        )
    r.call(*op, txn=t, note=note)
    commands(r, t)
    commit(r, t)
    return terminal(r, t)


def absent_epoch(r: Rest, marker: str) -> str:
    st, gen, desc = dg_get(r, marker)
    epoch = str(gen) if st == 200 else "none"
    r.run.w(f"absence epoch from marker: {epoch} (marker HTTP {st}, last op {desc!r})")
    return epoch


def verify_absent(r: Rest, name: str) -> bool:
    st, _, _ = rule_get(r, name)
    root = root_absent(r.run, "ltm rule", name)
    r.run.w(f"verified absence of {name}: REST HTTP {st}, tmsh absent {root}")
    return st == 404 and root


def step_c(run: Run, a: Rest, b: Rest) -> None:
    run.section("C: absence epoch across create, delete and recreate")
    obj = f"/Common/{NEW}"
    m = marker_name(obj)
    own(run, "ltm rule", NEW)
    own(run, "ltm data-group internal", m)
    root_absent(run, "ltm data-group internal", m)
    create = (
        "POST",
        RULES,
        {"name": NEW, "partition": "Common", "apiAnonymous": src("created")},
    )

    run.section("C1: first create from a verified absence with no marker")
    verify_absent(a, NEW)
    e0 = absent_epoch(a, m)
    stale_epoch = e0  # writer B also observes this baseline now, then stalls
    run.w(f"writer B observes the same baseline: absent, epoch {stale_epoch}")
    s = lifecycle(
        a,
        "create#1",
        fence_name(obj, "absent", e0),
        "create",
        m,
        create,
        "queue rule creation",
    )
    _, _, gx = rule_get(a, NEW)
    _, e1, _ = dg_get(a, m)
    run.w(f"RESULT C1: {s}; object generation {gx}; marker generation {e1}")

    run.section("C2: delete from the present revision")
    _, _, gx = rule_get(a, NEW)
    s = lifecycle(
        a,
        "delete#1",
        fence_name(obj, "present", str(gx)),
        "touch",
        m,
        ("DELETE", f"{RULES}/{tilde(NEW)}"),
        "queue rule deletion",
    )
    verify_absent(a, NEW)
    e2 = absent_epoch(a, m)
    run.w(f"RESULT C2: {s}; marker generation {e1} -> {e2}")

    run.section("C3: stale creator replays the earlier absence baseline")
    s = lifecycle(
        b,
        "stale create",
        fence_name(obj, "absent", stale_epoch),
        "touch",
        m,
        create,
        "queue rule creation from stale baseline",
    )
    ok = verify_absent(b, NEW)
    _, e2b, desc = dg_get(b, m)
    run.w(
        f"RESULT C3: {s}; object still absent {ok}; marker generation {e2b} ({desc!r})"
    )

    run.section(
        "C4: two fresh creators from the current absence epoch, committed together"
    )
    ea, eb = absent_epoch(a, m), absent_epoch(b, m)
    run.w(f"fresh epochs equal: {ea == eb}")
    fa, fb = fence_name(obj, "absent", ea), fence_name(obj, "absent", eb)
    own(run, "ltm data-group internal", fa)
    ts = {}
    for r, f, tag in ((a, fa, "A"), (b, fb, "B")):
        t = begin(r)
        fence_create(r, t, f)
        r.call(
            "PATCH",
            f"{FENCE_KIND}/{tilde(m)}",
            {"description": f"create#2 {tag}"},
            txn=t,
            note="queue marker touch",
        )
        r.call(
            "POST",
            RULES,
            {
                "name": NEW,
                "partition": "Common",
                "apiAnonymous": src(f"created#2 {tag}"),
            },
            txn=t,
            note="queue rule creation",
        )
        commands(r, t)
        ts[tag] = (r, t)
    gate = threading.Barrier(2)
    th = [
        threading.Thread(
            target=lambda r=r, t=t: (gate.wait(), commit(r, t, "concurrent commit"))
        )
        for r, t in ts.values()
    ]
    [x.start() for x in th]
    [x.join() for x in th]
    states = {tag: terminal(r, t) for tag, (r, t) in ts.items()}
    _, body, gx2 = rule_get(a, NEW)
    _, e3, desc = dg_get(a, m)
    run.w(
        f"RESULT C4: {states}; object source {body.splitlines()[1].strip() if body else '(absent)'}; "
        f"object generation {gx} -> {gx2}; marker generation {e2} -> {e3} ({desc!r})"
    )

    run.section("C5: retiring an absence fence re-opens a stale baseline (hazard)")
    _, _, gx = rule_get(a, NEW)
    s = lifecycle(
        a,
        "delete#2",
        fence_name(obj, "present", str(gx)),
        "touch",
        m,
        ("DELETE", f"{RULES}/{tilde(NEW)}"),
        "queue rule deletion",
    )
    verify_absent(a, NEW)
    old = fence_name(obj, "absent", stale_epoch)
    a.call(
        "DELETE", f"{FENCE_KIND}/{tilde(old)}", note="retire the first absence fence"
    )
    s = lifecycle(
        b,
        "stale create after retirement",
        old,
        "touch",
        m,
        create,
        "queue rule creation from the stale baseline",
    )
    st, _, _ = rule_get(b, NEW)
    run.w(
        f"RESULT C5: {s}; object HTTP {st} (a COMPLETED stale create shows retirement must wait for "
        "every holder of that baseline)"
    )


# D ---------------------------------------------------------------------------------
def step_d(run: Run, r: Rest, code: str, role: str) -> None:
    run.section("D: disconnected commit and reconciliation")
    _, _before, g0 = rule_get(r, RULE)
    f = fence_name(f"/Common/{RULE}", "present", str(g0))
    own(run, "ltm data-group internal", f)
    t = begin(r)
    fence_create(r, t, f)
    r.call(
        "PATCH",
        f"{RULES}/{tilde(RULE)}",
        {"apiAnonymous": src("disconnected commit")},
        txn=t,
        note="queue protected write",
    )
    commands(r, t)
    ctx = ssl.create_default_context()
    ctx.check_hostname, ctx.verify_mode = False, ssl.CERT_NONE
    c = http.client.HTTPSConnection(MGMT_HOST, MGMT_PORT, context=ctx, timeout=10)
    body = json.dumps({"state": "VALIDATING"})
    c.putrequest("PATCH", f"/mgmt/tm/transaction/{t}")
    for k, v in (
        ("X-F5-Auth-Token", r.token),
        ("Content-Type", "application/json"),
        ("Content-Length", str(len(body))),
    ):
        c.putheader(k, v)
    c.endheaders(body.encode())
    c.sock.shutdown(2)
    c.close()
    run.w(
        f'> PATCH /mgmt/tm/transaction/{t} {{"state":"VALIDATING"}}  [auth=X-F5-Auth-Token <token:{code}>] '
        "-- socket shut down immediately after the request, response never read"
    )
    r.call(
        "DELETE",
        f"/mgmt/shared/authz/tokens/{r.token}",
        note="abandon the session token",
    )
    time.sleep(3)
    run.section("D: new session reconciles")
    r2 = Rest(run, r.user, code + "2")
    r2.password, r2.secrets = r.password, dict(r.secrets)
    r2.call(
        "POST",
        "/mgmt/shared/authn/login",
        {"username": r.user, "password": r.password, "loginProviderName": "tmos"},
        auth="none",
        learn_token=True,
    )
    state = terminal(r2, t)
    _, after, g1 = rule_get(r2, RULE)
    fst, fgen, _ = dg_get(r2, f)
    applied = "disconnected commit" in after
    run.w(
        f"RESULT D: transaction {state}; write applied {applied} (generation {g0} -> {g1}); fence HTTP {fst} "
        f"generation {fgen}; reconciled outcome "
        f"{'committed' if applied and fst == 200 else 'not committed' if not applied and fst == 404 else 'INCONSISTENT'}"
    )
    r2.call(
        "DELETE",
        f"/mgmt/shared/authz/tokens/{r2.token}",
        note="revoke reconciliation token",
    )


# E ---------------------------------------------------------------------------------
def step_e(run: Run, roles: list[tuple[str, str]]) -> None:
    run.section("E: transaction privileges per role (fence kind + rule-source PATCH)")
    for code, role in roles:
        run.section(f"E role {role}")
        r = user(run, code, role)
        try:
            _, _, g = rule_get(r, RULE)
            f = fence_name(f"/Common/{RULE}", "present", f"{g}:{role}")
            own(run, "ltm data-group internal", f)
            t = begin(r)
            if not t:
                run.w(f"RESULT E {role}: begin refused")
                continue
            q1, _ = fence_create(r, t, f)
            q2, _ = r.call(
                "PATCH",
                f"{RULES}/{tilde(RULE)}",
                {"apiAnonymous": src(f"role {role}")},
                txn=t,
                note="queue rule-source PATCH",
            )
            commands(r, t)
            c, _ = commit(r, t)
            state = terminal(r, t)
            _, body, _ = rule_get(r, RULE)
            fst, _, _ = dg_get(r, f)
            t2 = begin(r)
            d = 0
            if t2:
                fence_create(r, t2, f + "_d")
                d, _ = r.call("DELETE", f"/mgmt/tm/transaction/{t2}", note="discard")
                own(run, "ltm data-group internal", f + "_d")
            run.w(
                f"RESULT E {role}: begin ok; queue fence {q1}; queue rule PATCH {q2}; commit {c} -> {state}; "
                f"rule written {f'role {role}' in body}; fence HTTP {fst}; discard {d}"
            )
        finally:
            if r.token:
                r.call(
                    "DELETE",
                    f"/mgmt/shared/authz/tokens/{r.token}",
                    note="revoke own token",
                )


def step_f(run: Run) -> None:
    run.section("F: HA writer change and device-group sync")
    run.tmsh("tmsh list cm device-group one-line")
    run.tmsh("tmsh show cm sync-status")
    run.tmsh("tmsh list cm device one-line | cut -c1-200")
    run.w(
        "RESULT F: not run -- standalone VE; no sync-failover device group or peer to change writer or sync to"
    )


def main() -> None:
    run = Run(CASE, "cooperative transaction fencing over iControl REST")
    run.inventory()
    run.section("setup (root over ssh/tmsh)")
    ok, _ = run.merge(
        "ltm rule",
        RULE,
        write_conf(
            CASE, f"{RULE}.conf", f"ltm rule /Common/{RULE} {{\n{src('initial')}\n}}\n"
        ),
    )
    if not ok:
        raise SystemExit("protected rule rejected")
    for n in (NEW, BAD):
        run.require_absent("ltm rule", n)
    run.extra_cleanup.append(
        (
            "delete every probe fence and marker data-group by prefix",
            (
                f"for d in $(tmsh list ltm data-group internal one-line 2>/dev/null | grep -o '{N}[A-Za-z0-9_-]*'); do "
                f"tmsh delete ltm data-group internal $d; done; "
                f"tmsh list ltm data-group internal one-line 2>/dev/null | grep -c {N}"
            ),
        )
    )
    run.w(f"management endpoint: {rr.MGMT}; fence kind {FENCE_KIND}")
    a = user(run, "fa", "manager")
    b = user(run, "fb", "manager")
    try:
        step_a(run, a, b)
        step_b(run, a)
        step_c(run, a, b)
        step_d(run, b, "fb", "manager")
    finally:
        if a.token:
            a.call(
                "DELETE",
                f"/mgmt/shared/authz/tokens/{a.token}",
                note="revoke own token",
            )
    step_e(
        run,
        [
            ("fradm", "resource-admin"),
            ("fmgr", "manager"),
            ("firm", "irule-manager"),
            ("faped", "application-editor"),
            ("fopr", "operator"),
        ],
    )
    step_f(run)


if __name__ == "__main__":
    main()
