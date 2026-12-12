# SPDX-License-Identifier: AGPL-3.0-or-later
"""Shared driver for the BIG-IP 21 follow-up probes (runbook open comparisons).

Runs on the lab client host (`dev`, 192.168.9.80) and drives the appliance over
ssh (host alias `bigip`). Every object it creates is probe-owned:

- names carry the `__tcl_lsp_probe_fu21_` prefix;
- each name is checked absent before it is created, and a collision aborts the
  run without touching the existing object;
- teardown deletes only the names this run created, in reverse creation order,
  and is registered with ``atexit`` and for SIGINT/SIGTERM/SIGHUP (the Python
  equivalent of the shell EXIT trap the cleanup contract asks for);
- every delete is followed by an absence proof;
- ``tmsh save sys config`` is never run.

The transcript written by :class:`Run` is the raw evidence: inventory, initial
state, every tmsh command and its output, the probe's /var/log/ltm lines,
client and backend observations, teardown output and the restored state.
"""

from __future__ import annotations

import atexit
import datetime as _dt
import os
import shlex
import signal
import subprocess
import sys
import time
from pathlib import Path

APPLIANCE = os.environ.get("FU21_APPLIANCE", "bigip")
PREFIX = "__tcl_lsp_probe_fu21_"
PROBES = Path(__file__).resolve().parents[2]
RESULTS = PROBES / "results" / "bigip-21-follow-up"
IRULES = PROBES / "irules" / "bigip-21-follow-up"


def utc() -> str:
    return (
        _dt.datetime.now(_dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.%fZ")[:-4] + "Z"
    )


def ssh(cmd: str, timeout: int = 120) -> tuple[int, str]:
    p = subprocess.run(
        ["ssh", "-q", "-o", "LogLevel=ERROR", APPLIANCE, cmd],
        check=False,
        capture_output=True,
        text=True,
        timeout=timeout,
    )
    return p.returncode, (p.stdout + p.stderr)


class Run:
    """One probe run: owned objects, transcript and teardown."""

    def __init__(self, probe_id: str, title: str):
        self.probe_id = probe_id
        self.owned: list[tuple[str, str]] = []  # (tmsh kind, name)
        self.extra_cleanup: list[tuple[str, str]] = []  # (label, remote cmd)
        self._torn_down = False
        RESULTS.mkdir(parents=True, exist_ok=True)
        stamp = _dt.datetime.now(_dt.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
        self.path = RESULTS / f"{probe_id}-{stamp}.txt"
        self.out = self.path.open("w", encoding="utf-8")
        self.w(f"# {probe_id}: {title}")
        self.w(f"# transcript started {utc()} on client host {os.uname().nodename}")
        self.w(
            f"# driver: {Path(sys.argv[0]).name} {' '.join(shlex.quote(a) for a in sys.argv[1:])}"
        )
        atexit.register(self.teardown)
        for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
            signal.signal(sig, self._on_signal)

    # transcript -----------------------------------------------------------
    def w(self, line: str = "") -> None:
        self.out.write(line + "\n")
        self.out.flush()

    def section(self, name: str) -> None:
        self.w()
        self.w(f"======== {name} ({utc()}) ========")

    def block(self, text: str) -> None:
        for line in text.rstrip("\n").splitlines():
            self.w("  " + line)

    def tmsh(self, cmd: str, timeout: int = 180) -> tuple[int, str]:
        rc, out = ssh(cmd, timeout=timeout)
        self.w(f"$ {cmd}")
        self.block(out)
        self.w(f"  [rc={rc}]")
        return rc, out

    # inventory and state ------------------------------------------------
    def inventory(self) -> None:
        self.section("inventory")
        self.tmsh("tmsh show sys version")
        self.tmsh("tmsh list sys provision one-line | grep -v '{ }'")
        self.tmsh("tmsh show sys tmm-info | grep -E '^Sys::TMM'")
        self.state("initial state")

    def state(self, label: str) -> None:
        self.section(label)
        self.tmsh(
            "for k in 'ltm virtual' 'ltm pool' 'ltm rule' 'ltm profile client-ssl' "
            "'ltm profile http2' 'ltm profile one-connect' 'ltm data-group internal' "
            "'ltm rule-profiler'; do "
            'printf \'%s: %s\\n\' "$k" "$(tmsh list $k one-line 2>/dev/null | grep -c '
            + PREFIX
            + ')"; done'
        )
        self.tmsh(
            "tmsh list ltm virtual one-line 2>/dev/null | grep -c . ; echo virtuals-total"
        )

    # object lifecycle -----------------------------------------------------
    def exists(self, kind: str, name: str) -> bool:
        rc, _ = ssh(f"tmsh list {kind} {name} >/dev/null 2>&1")
        return rc == 0

    def require_absent(self, kind: str, name: str) -> None:
        if not name.startswith(PREFIX):
            raise SystemExit(f"refusing non-probe name {name}")
        if self.exists(kind, name):
            self.w(
                f"ABORT: {kind} {name} already exists; refusing to modify an existing object"
            )
            raise SystemExit(2)
        self.w(f"absent before create: {kind} {name} (ok)")

    def merge(self, kind: str, name: str, conf: Path) -> tuple[bool, str]:
        """Collision-check, then load one object from ``conf`` with merge."""
        self.require_absent(kind, name)
        remote = f"/var/tmp/{conf.name}"
        subprocess.run(
            ["scp", "-q", "-o", "LogLevel=ERROR", str(conf), f"{APPLIANCE}:{remote}"],
            check=True,
        )
        rc, out = self.tmsh(f"tmsh load sys config merge file {remote}; rm -f {remote}")
        ok = self.exists(kind, name)
        if ok:
            self.owned.append((kind, name))
        self.w(
            f"LOAD {kind} {name}: {'ACCEPTED' if ok else 'REJECTED'} (merge rc={rc})"
        )
        return ok, out

    def modify(self, cmd: str) -> tuple[int, str]:
        assert PREFIX in cmd
        return self.tmsh(cmd)

    def teardown(self) -> None:
        if self._torn_down:
            return
        self._torn_down = True
        self.section("teardown (probe-owned names only, reverse creation order)")
        for label, cmd in self.extra_cleanup:
            self.w(f"-- {label}")
            self.tmsh(cmd)
        for kind, name in reversed(self.owned):
            self.tmsh(f"tmsh delete {kind} {name}")
        self.section("absence proof")
        for kind, name in self.owned:
            gone = not self.exists(kind, name)
            self.w(
                f"CLEANUP-PROOF {kind} {name} = {'absent (ok)' if gone else 'STILL PRESENT (FAIL)'}"
            )
        self.state("restored state")
        self.w("save sys config: NOT RUN")
        self.w(f"# transcript ended {utc()}")
        self.out.close()
        print(f"transcript: {self.path}")

    def _on_signal(self, signum, _frame):
        self.w(f"signal {signum}: tearing down")
        self.teardown()
        raise SystemExit(128 + signum)

    # logs ----------------------------------------------------------------------
    def log_mark(self) -> int:
        _, out = ssh("wc -l < /var/log/ltm")
        return int(out.strip())

    def log_since(
        self, mark: int, pattern: str, label: str = "appliance /var/log/ltm"
    ) -> list[str]:
        time.sleep(1.5)
        _, out = ssh(
            f"tail -n +{mark + 1} /var/log/ltm | grep -E {shlex.quote(pattern)}"
        )
        lines = [l for l in out.splitlines() if l.strip()]
        self.section(f"{label} lines matching {pattern!r} since line {mark + 1}")
        self.block("\n".join(lines) if lines else "(none)")
        return lines


def write_conf(case_dir: str, filename: str, text: str) -> Path:
    d = IRULES / case_dir
    d.mkdir(parents=True, exist_ok=True)
    p = d / filename
    p.write_text(text, encoding="utf-8")
    return p
