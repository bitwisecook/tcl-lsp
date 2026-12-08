## Summary

- Fixes #2276. `interp create {a x2}` in tclvm created a direct child named `a x2` of the current interpreter. C Tcl creates `x2` beneath `a`. As a result, `interp slaves a` was empty and `interp exists {a x2}` was 0, where all five pinned releases print `x2` and `1`.
- `interp_create_cmd` now splits the path with `Value::as_list` and resolves the leading elements through `Vm::resolve_interp_path`, the path owner #2273 finished. It then runs the existing duplicate check and `create_child` inside the parent (`in_interp`), so effective safety, startup and rollback come from the existing lifecycle owner.
- These C behaviours are kept:
  - A one-element path names the child by its whole word (`[list {a b}]` creates `{a b}`).
  - A missing parent names the parent path: `could not find interpreter "q"`.
  - A duplicate names the leaf.
  - A malformed path raises the list error.
  - The result is the path as written.

## Validation

Pinned C Tcl from `make ensure-tcl-deps`: 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0.

- [x] Issue script on fresh `tclvm --tcl-version X`, on top of rust with #2273: matches tclsh on stdout, stderr and exit status on all five releases. The issue's own script (`interp children`) matches on 8.6, 9.0 and 9.1. All 21 control rows (one-element whole-word names, a missing parent, duplicates, a malformed path, safe parents) match on all five releases.
- [x] New `safe_interp_e2e::interp_create_places_a_nested_path_beneath_its_parent` (expectations are the identical output of all five tclsh releases). It failed before (`V8_4: {a x2} {} 0`) and passes after.
- [x] `LANG=C.UTF-8 cargo test -p tcl-vm --no-fail-fast`: 1752 passed, 0 failed.
- [x] `make rust-check`: pass, including `cargo xtask command-backing --check`.
- [x] `make prep-pr`: pass.

Not in this PR: C 8.5+ give `TCL LOOKUP INTERP <path>` for a missing parent where tclvm gives `NONE` (audit finding C122). That fix goes with #2342's shared error builder.

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [x] Did this change alter a compiler fact contract? No. Runtime only.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3MMf7MtjHZG48h93SS
