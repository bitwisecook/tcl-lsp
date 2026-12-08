# #2276 — `interp create` places a multi-element path beneath its parent

Owner: group 2 agent.

Ownership check (2026-12-08): no assignee, PR or remote branch. "Verified fixed on `work`" (0fdfff45b0) is on the
separate `origin/work` line, not an ancestor of `origin/rust` d7c1f7b7. No archived draft in worktrees.tsv/patches.

## C oracle (pinned 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0)

`controls.tcl` → `c-<release>.txt`, identical on all five. C quirks kept: a one-element path names the child by
its whole word (`[list {a b}]` creates `{a b}`, so `interp exists [list {a b}]` is 0); a missing parent names only
the parent path (`could not find interpreter "q"`); duplicates name the leaf; a malformed path raises the list
error. `errorcodes.tcl`: C 8.5+ give `TCL LOOKUP INTERP q` for a missing parent (C122, queued with #2342).

## Regression first

`safe_interp_e2e::interp_create_places_a_nested_path_beneath_its_parent` (expectations = `regression.tcl`, all five
releases identical) failed before (`red.log`: `V8_4: {a x2} {} 0`) and passes after (`green.log`).

## Fix

`interp_create_cmd` splits the path with `Value::as_list`, resolves the leading elements through
`Vm::resolve_interp_path`, and runs the existing duplicate check and `create_child` inside the parent with
`in_interp`, so effective safety, startup and rollback come from the existing lifecycle owner. A one-element path
keeps C's whole-word name. The result is the path as written.

## Product (fresh tclvm)

- #2276 branch alone (`/home/user/wt-2276`): `regression.tcl` MATCH on all five; `repro.tcl` line 3
  (`interp exists {a x2}`) still differs (`issue-exact-2276-only.txt`) because exists is #2273's lookup.
- #2273 + #2276 overlay (`/home/user/wt-combo`, both diffs on rust d7c1f7b7): `repro.tcl`, `issue-exact.tcl`
  (8.6–9.1, `interp children`) and all 21 `controls.tcl` rows MATCH (`*-with-2273.txt`).

Land after #2273.
