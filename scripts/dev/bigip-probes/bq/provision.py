#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Provision or deprovision one module on the lab BIG-IP and wait until it is usable again.

Usage: provision.py MODULE LEVEL      (LEVEL: nominal, minimum, dedicated or none)
Waits for mcpd `phase running`, the failover prompt `Active` and TMM up for 60 s (provisioning restarts services).
"""

from __future__ import annotations

import subprocess
import sys
import time

import lab


def state() -> str:
    return lab.bigip(
        "tmsh -q show sys mcp-state field-fmt 2>/dev/null | grep -E 'phase'; cat /var/prompt/ps1 2>/dev/null; "
        "bigstart status tmm 2>/dev/null | head -1"
    ).stdout


def wait_ready(timeout: int = 1200) -> bool:
    t0, stable = time.time(), 0
    while time.time() - t0 < timeout:
        time.sleep(15)
        try:
            s = state()
        except (OSError, subprocess.SubprocessError):
            stable = 0
            continue
        ok = "phase running" in s and "Active" in s and " run (pid" in s
        stable = stable + 15 if ok else 0
        if stable >= 60:
            return True
    return False


def main() -> int:
    module, level = sys.argv[1], sys.argv[2]
    r = lab.bigip(f"tmsh modify sys provision {module} level {level} 2>&1; echo rc=$?")
    print(r.stdout.strip())
    if "rc=0" not in r.stdout:
        return 1
    ok = wait_ready()
    print(
        lab.bigip(f"tmsh -q list sys provision {module} one-line").stdout.strip(),
        "ready" if ok else "NOT READY",
    )
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
