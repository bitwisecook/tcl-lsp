# Native Tcltest namespace exports for #3012 (C148)

Tcl 8.4–8.6 each exports 41 commands. Tcl 9.0–9.1 each exports the same 40 names after `bytestring` is excluded. On every pin, all the returned `namespace export` patterns are literal command tails, and the set of available commands matching them equals the set imported by `namespace import ::tcltest::*`. The matching 8.4 and 9.0 lists also reproduce the group 4 archive. [Native patterns, qualified commands and imports](results.tsv) · [Archived group 4 analysis](../../2287/group4/README.md)

| Tcl | tcltest | `info commands ::tcltest::*` | Export patterns | Effective exports |
| --- | --- | ---: | ---: | ---: |
| 8.4.20 | 2.2.11 | 99 | 41 | 41 |
| 8.5.19 | 2.3.8 | 101 | 41 | 41 |
| 8.6.18 | 2.5.11 | 104 | 41 | 41 |
| 9.0.5 | 2.6.1 | 106 | 40 | 40 |
| 9.1.0 | 2.6.0 | 105 | 40 | 40 |

- `namespace import ::tcltest::test*` binds `test`, `testConstraint` and `testsDirectory` on every pin. The exact import of `cleanupTests` also binds on every pin.
- The Tcl 8.4 and 8.5 package sources declare and define `bytestring` directly. The Tcl 8.6, 9.0 and 9.1 sources guard both declarations with `if {![package vsatisfies [package provide Tcl] 9.0-]}`. The exact import succeeds and creates an alias on 8.x. On 9.x the exact import returns 0 with no alias. The product's vendored `tcltest.tcl` is byte-identical to the Tcl 9.0.5 source. [Package source paths, line numbers and hashes](package-sources.tsv)
- Tcl 9.0.5 and 9.1.0 provide qualified `::tcltest::testIterations` through `Option -iterations`. Their package sources leave it outside the namespace export declarations. An exact import returns 0 with no alias on every pin, including the two where direct qualified lookup finds it.

## Registry baseline

The product snapshot here is `origin/rust` at `5fef6418a5dbaa343c64191c5fb7baa8a9b7028f`, read using `git show`. It supplies 42 specs for `tcltest::*`, covering all 41 native export names plus `testIterations`. `CommandSpec::DEFAULT` leaves `is_namespace_exported` false, and only the `test` spec sets it true. All 40 commands exported on both major lines already have `ALL_TCL` surfaces. The `bytestring` spec already has `SpecSurface::TCL8X`, and `testIterations` has a tcltest 2.6 introduction lifecycle. [Registry comparison for every name](registry-specs.tsv) · [Spec roster](https://github.com/bitwisecook/tcl-lsp/blob/5fef6418a5dbaa343c64191c5fb7baa8a9b7028f/rust/tcl-registry/src/commands/stdlib/mod.rs#L402-L465) · [Existing bytestring release restriction](https://github.com/bitwisecook/tcl-lsp/blob/5fef6418a5dbaa343c64191c5fb7baa8a9b7028f/rust/tcl-registry/src/commands/stdlib/tcltest__bytestring.rs#L22-L37)

`ImportScan::exported` routes literal imports and the wildcard export index through `exported_spec`. This checks the export flag and calls `command_is_available`. On a native Tcl profile, `available_spec` uses the profile's `SurfaceQuery` through `CommandRegistry::get_for_surface`, which already applies the `TCL8X` gate. The realm uses `ResolvedContext::resolve_spec` for profiles with a derived context instead of their own core point. `bytestring` therefore inherits release filtering through the existing registry surface owner. [Import consumers](https://github.com/bitwisecook/tcl-lsp/blob/5fef6418a5dbaa343c64191c5fb7baa8a9b7028f/rust/tcl-compiler/src/realm.rs#L1556-L1599) · [Profile availability lookup](https://github.com/bitwisecook/tcl-lsp/blob/5fef6418a5dbaa343c64191c5fb7baa8a9b7028f/rust/tcl-compiler/src/realm.rs#L1197-L1217)

## Replay

Run against interpreters provisioned by the product checkout's `make ensure-tcl-deps`. Set `TCL_LSP_TCL_BIN_DIR` or put `tclsh8.4` through `tclsh9.1` on `PATH`. The harness checks the reported patchlevel before accepting a result.

```bash
receipt_dir=/path/to/chunk02-native
export TCL_LSP_TCL_BIN_DIR=/path/to/pinned-bin
replay_dir=$(mktemp -d)
python3 "$receipt_dir/replay.py" --output-dir "$replay_dir"
cmp "$receipt_dir/results.tsv" "$replay_dir/results.tsv"
```

The replay uses a fresh process for each Tcl release. It writes the command, stdout, stderr and exit status under that patchlevel in the output directory. With no `--output-dir`, it creates a fresh temporary directory. [Tcl probe](probe.tcl) · [Replay harness](replay.py)
