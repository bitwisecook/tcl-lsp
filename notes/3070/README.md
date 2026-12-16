# #3070: realm imports, namespace deletion and renamed-procedure hover

Chunk 01 candidate: branch `claude/2.2.8-01-3070` from `rust` `13bd4b78`, head `967bd5c5`.

## Fixtures

The `imp*.tcl` and `del*.tcl` fixtures are the ten cases in the compiler regression `imports_and_namespace_deletion_update_the_command_tables_issue_3070`. Each one prints `imported` or `local` where the document's procedure runs. On every line tagged `;# BUILTIN` it prints `1` on Tcl 8.4.20 and 8.5.19 and `0` on 8.6.18, because the built-in `format` rejects `%b` before 8.6.

- `imp0`: an import into `::n`; the global and `::m` calls stay built-in.
- `imp1`: a global `-force` import.
- `imp2`: a glob import.
- `imp3`: an unforced global import that collides with the built-in, so nothing is imported.
- `imp4`: `namespace export -clear` before the import.
- `imp5`: `namespace forget`.
- `imp6`: deleting the source namespace.
- `del0`: deleting the namespace, then recreating it.
- `del1`: deleting a parent namespace.
- `del2`: deleting a sibling namespace.

## Replay on fresh `967bd5c5` products

The CLI and the settled LSP were compared under Tcl 8.4, 8.5, 8.6, 9.0 and 9.1.

[`967bd5c5-regression-replay.json`](repros/967bd5c5-regression-replay.json) covers the ten fixtures. All 50 rows agree. W138 appears only on `;# BUILTIN` lines, and only under 8.4 and 8.5.

[`967bd5c5-validator-replay.json`](repros/967bd5c5-validator-replay.json) comes from the #2065 validator harness, run as [`validator-run.py`](repros/validator-run.py) (paths only changed; set `SCRATCH`).

- The 15 original and 40 namespace comparisons are unchanged.
- All 95 native runs exit 0 with empty stderr.
- The own controls report 0 findings. The validator reported F1, F1b and F2 at `8fd3a919`.
- F3: hover on `fmt2` shows `proc ::n::fmt2 {args} {...}`. Definition lands on the `proc ::n::format` header at line 1, under the existing rename contract (steward decision Q01.6).

Both regressions fail on `13bd4b78`. The compiler test reports W138 at line 7, the imported call. The hover test gets no hover on `fmt2`. `make rust-check` and `make prep-pr` passed on `967bd5c5`.
