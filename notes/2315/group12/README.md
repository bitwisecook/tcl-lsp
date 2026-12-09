# #2315 — group 12

Branch claude/great-wozniak-qjg1pn-2315, commit 82c453f25a on rust
14ab98ca7d. PR #2833.

Three subcommand-gate readers remained on rust at a44291bb28, though the issue
was closed upstream:

- the release name, for string, dict, file, info, binary, chan and encoding;
- the surface name, for the VM's array gate;
- the gate profile, for namespace and trace.

A tk pin's surface spans the whole ladder while its core runs 8.6. So the
VM's array gate admitted `array for` and `array f` under tk, where tclsh 8.6
refuses both.

Fix: `gate_profile(surface, release)` is the only reader in each runtime.

- It keeps the surface when that is a catalogue profile.
- Otherwise it falls back to the plain release profile. That covers the
  permissive fallback and the tk ingress.
- Membership is a pointer-equal `DialectProfile::find(surface.name)`.
  Enumerating `DialectProfile::all()` there failed
  `cargo xtask catalogue-callers --check`.
- `release_subcommands(surface, release, command, table)` memoises on
  (command, surface, release).
- codegen_abi.rs guarded-intrinsic admission is the documented exception:
  core registry, fails closed.

Test `a_tk_pin_gates_subcommands_at_its_86_point` holds a tk pin to a tcl8.6
pin on 10 rows. It is in tcl-vm tests/cross_version_command_surface_e2e.rs and
runtime tests/ensemble_release_surface.rs.

Red (fix reverted, test kept): both runtimes answered `array for {k v} x {}`
under tk with `"x" isn't an array`. tcl8.6 refuses it with
`unknown or ambiguous subcommand "for": must be exists, get, names, set, size, or unset`.

Green, one Cargo command at a time (per-worktree target, LANG=C.UTF-8):

```
cargo test -p tcl-vm --no-fail-fast                 1752 passed, 0 failed
make runtime-rust-test                              1030 passed, 0 failed
cargo xtask command-backing --check                 OK
cargo xtask catalogue-callers --check               OK (27 files, all on the allowlist)
make rust-check                                     exit 0
```

On rust 14ab98ca7d after the move:

```
cargo test -p tcl-vm --test cross_version_command_surface_e2e    40 passed
cargo test --locked --features engine --test ensemble_release_surface (runtime/rust)    9 passed
make prep-pr                                        exit 0
```

Witnesses for C172 (compiled `array for` at 8.6) are in witness/. That is
separate from this fix.
