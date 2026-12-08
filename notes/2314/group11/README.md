# #2314 — group 11 receipts

Owner: group 11 agent (session_017u5g3JVd1qKpkKB6WB3owE).

## Status on `rust`

GitHub closed #2314 on 2026-11-12 with commit 7b1bbb01a1 ("Make tk a runnable compile target on its 8.6
core"). That commit is **not** an ancestor of `origin/rust` (`git merge-base --is-ancestor` → no). The `rust`
history of `rust/tcl-dialect/src/profile.rs` has no equivalent.

## Product reproduction (rust 79857da2, `target/debug/tcl` sha256 in `tcl-binary.sha256`)

```
tcl compwasm --dialect D plain.tcl -o tk-D.wasm      # plain.tcl: set x 1; puts $x
python3 wasm_custom.py tk-D.wasm                     # decodes the tcl.manifest custom section
```

| D | exit | manifest environment / release | package floors |
|---|---|---|---|
| `tk` | 0 | **`tcl` / `9.0`** | none |
| `tcl8.6` | 0 | `tcl8.6` / `8.6` | Itcl 4.2, Tk 8.6, tcltest 2.5.11 |
| `tcl9.0` | 0 | `tcl9.0` / `9.0` | Itcl 4.2, Tk 9.0, tcltest 2.6.1 |

A module compiled for the tk environment states plain Tcl 9.0, as the issue says (`manifest-*.txt`,
`compwasm-*.std*`). `tcl dis --dialect tk` gives the same bytecode as 8.6 and 9.0 and prints no identity. No
shipped product runs a VM pinned to tk: `tclvm` pins only release names, and the debugger is fixed at
`tcl9.0`. So the WASM manifest is the product surface for this defect.

## Next

Review 7b1bbb01a1 (base, scope, tests) against `rust`, then reproduce it test-first through `compwasm`'s
manifest.
