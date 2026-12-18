# Chunk 14 (#3060 / PR #3127) adversarial validation

Validator run for the steward, 2026-12-17/18. Nothing was committed, pushed, filed or commented. Product code is untouched.

## Verdict: PARTIAL

- **The claim holds.** Every Part 1 receipt replays on a fresh build of `3c98db1e3a`. The false E003 on `create`/`new` for `::tcl::chan::core`, `::tcl::chan::events` and `::tcl::transform::core` is gone in all 1,458 fixtures on tcl8.6, 9.0 and 9.1, in CLI and in settled LSP. Hover and completion for the classes improved.
- **No collateral damage in the neighbouring rows.** 378 other `misc_ext.rs` rows, 1,046 arity fixtures, 2 dialects: 1,034 cells are byte-identical between base and fixed. The 12 that differ are the three classes themselves.
- **But the model is not as strict as the PR claims**, and it silently drops four true positives that base reported (by accident of the old `exact(1)` arity):
  1. a wrong subcommand on a class with two or more extra args (`::tcl::chan::core frobnicate a b`);
  2. extra constructor args to `tcl::chan::events` (its Tcllib constructor takes none);
  3. the arity of a method added with `oo::define <registry class> method ...`;
  4. wrong or unknown methods on an instance of a registry class, which are not checked at all (the arities the PR declares for `initialize`/`finalize`/`watch` never fire).
- 37 of the 110 cells that changed on tcl9.0 are scored as regressions against tclsh. Every one is explained in `results/changes.tsv`. They split into "accidental true positive of the old bug", "E002 inside `catch` (generic analyser behaviour)" and the four items above (22 cells).
- Not FAIL: the bug in #3060 is fixed and nothing regressed outside the three classes. Not PASS: the "wrong subcommand must still error" expectation is only met in the cases that base also missed.

## Binaries

Built in throwaway worktrees (since removed). `source scripts/dev/agent-build-env.sh` (`CARGO_INCREMENTAL=0`, `CARGO_PROFILE_DEV_DEBUG=0`), `.deps` copied from `/home/user/rc/rust/.deps`, `cargo build -q -p tcl-cli -p tcl-lsp-server`, debug profile. One `target` per worktree, deleted after copying out the two binaries (`scripts/build.sh`, `results/build.log`).

| | fixed | base |
|---|---|---|
| commit | `3c98db1e3a1534c32a2eba5ff032552c5603d5d0` (merge of #3127) | `1d668a114c0f5eab3c70e5ad08ff238bb9083d93` (`3c98db1e3a^1`) |
| `tcl --version` | `tcl 2.2.7-696+g3c98db1e` | `tcl 2.2.7-691+g1d668a11` |
| `tcl` mtime | 2026-12-17 22:28:01Z | 2026-12-17 22:34:26Z |
| `tcl-lsp-server` mtime | 2026-12-17 22:28:02Z | 2026-12-17 22:34:26Z |
| path | `/tmp/claude-0/s/252694261972/scratchpad/v3060/bin/fixed/` | `/tmp/claude-0/s/252694261972/scratchpad/v3060/bin/base/` |

Oracle: `~/.local/bin/tclsh8.4` to `tclsh9.1` (8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0) with `TCLLIBPATH=/home/user/tcl-lsp/tmp/tcllib-2.0/modules` (Tcllib 2.0, the same tree chunk 14 used). tclsh8.4 has no Tcllib support for these packages and tclsh8.5 here has no TclOO, so both error on every fixture. Treat the 8.4/8.5 columns as "no oracle signal".

Positions: **CLI is 1-based line:col, LSP is 0-based line:col**, both labelled below.

## Part 1: replay of chunk 14's receipts (fixed; base shown for contrast)

Cases are copies of `/home/user/audit/notes/3060/merged-3c98db1e/cases/` (in `part1/`). Reproduce with `scripts/part1.py` and `scripts/lsp_run.py`; raw output is in `results/part1-cli.md`, `results/part1-lsp-fixed.json` and `results/part1-lsp-base.json`.

| case | dialect | CLI fixed (1-based) | CLI base (1-based) | LSP settled fixed (0-based) | LSP settled base (0-based) | tclsh | claim |
|---|---|---|---|---|---|---|---|
| repro (3 x `create`) | 8.6 | clear | E003@5:36, 6:40, 7:46 | clear | E003@4:35, 5:39, 6:45 | ok | holds |
| repro | 9.0 | clear | same three | clear | same three | ok | holds |
| repro | 9.1 | clear | same three | not run (task: 8.6/9.0) | - | ok | holds |
| forms2 (`new` x3, subclass `Handler create`) | 8.6 | clear | E003@5:36, 6:40, 7:46 | clear | E003@4:35, 5:39, 6:45 | ok | holds |
| forms2 | 9.0 | clear | same | clear | same | ok | holds |
| forms2 | 9.1 | clear | same | not run | - | ok | holds |
| c-noname (`create` no name) | 8.6/9.0/9.1 | E002@2:1 | clear | E002@1:0 (8.6, 9.0) | clear | error (`wrong # args: should be "::tcl::chan::core create objectName ?arg ...?"`) | holds, and the E002 is new with the fix |
| c-norequire (W120 control) | 8.6/9.0/9.1 | W120@1:8 | W120@1:8 | W120@0:7 (8.6, 9.0) | W120@0:7 | error (`invalid command name "::tcl::chan::core"`) | holds, unchanged |

The `Handler` subclass of `::tcl::chan::events` and `Handler create ::AuditHandler` are clear in every cell. Chunk 14's receipts reproduce exactly.

## Part 2: adversarial fixtures

**1,458 fixtures** (`fixtures/` 412 hand-built, `nearby/` 1,046 generated; manifest `fixtures/MANIFEST.json`), scored against tclsh with Tcllib 2.0.

Class usage covered: `create` with 0/1/2/3 args, `new` with 0/1/2 args, variable/relative/braced names, inside proc/namespace/catch/eval/uplevel/after; every instance method from the real source (`initialize`, `finalize`, `destroy`, `watch`, `allow`, `disallow`, private `Allowance`/`Update`/`Post`, and non-methods `read`/`write`/`blocked`/`allowance`) with right and wrong arity; `chan create` (real handler subclass, plain class, wrong mode, `chan push` for the transform); `info object class|isa`, `info class superclasses|subclasses|instances|methods|constructor`; `oo::define`, `oo::objdefine`, `mixin`, subclass with/without `superclass`, constructors with `next`, `my`, `self method`, deep chains, multiple superclasses; a class called as a plain command with wrong/prefix/capitalised/unknown subcommand, bare name, `destroy`, `destroy x`; 28 `package require` variants (each class, `virtchannel_core`, pinned, range, `-exact`, in `catch`/proc/namespace, none, wrong name); 20-odd edge forms (`{*}`, `eval`, `interp alias`, `rename`, user class with the same name, shadowing proc).

Nearby regression: every `("name", Arity::...)` row of the base `misc_ext.rs` (378 commands, ~375 of them untouched by #3127) called with arity min-1, min and max+1, with the right `package require`.

### Method note (important for anyone reusing the scripts)

`tcl diag a.tcl b.tcl ...` carries state between files: a class or method defined in one file changes diagnostics in another (`results/leak-check-all.json`: 55 of 360 sampled single-vs-batch comparisons differed, mostly on 8.4/8.5/jim, e.g. `b-core-m09.tcl` gets a W308 in the batch only; one base cell on tcl8.6 differs too). I could not reduce it to a two-file repro. So fixtures that define anything (`oo::`, `proc`, `namespace eval`, `mixin`, `superclass`, ...) were run one process per file, and the rest in one batch per binary and dialect (`scripts/run_hybrid.py`). The batch-only first run is kept as `results/cli-batch-contaminated-*.json` for transparency and was not used for any number below. The nearby fixtures define nothing; their batch was checked against single runs (0 mismatches in 14 samples).

Coverage was limited by a very loaded machine (load average 18 to 29): tcl9.0 and tcl8.6 have all 412 fixtures; tcl9.1 and tcl8.5 have 328 (286 definer-free fixtures plus every third definer); tcl8.4 and Jim have only the 286 definer-free fixtures.

### CLI totals (412 fixtures; error-severity diagnostic vs tclsh error)

AGREE_CLEAN = no error and tclsh ok; AGREE_ERR = error and tclsh error; FALSE_POS = error but tclsh ok; MISS = no error but tclsh error. Most MISS rows are errors that only exist at runtime (state, handler behaviour) or that the analyser reports as a warning (W120); those are not bugs of this PR. The Jim column has no oracle.

| binary | dialect | n | AGREE_CLEAN | AGREE_ERR | FALSE_POS | MISS |
|---|---|---|---|---|---|---|
| fixed | tcl8.6 | 412 | 237 | 36 | 4 | 135 |
| base | tcl8.6 | 412 | 184 | 68 | 57 | 103 |
| fixed | tcl9.0 | 412 | 238 | 36 | 4 | 134 |
| base | tcl9.0 | 412 | 184 | 67 | 58 | 103 |
| fixed | tcl9.1 | 328 | 172 | 28 | 4 | 124 |
| base | tcl9.1 | 328 | 125 | 57 | 51 | 95 |
| fixed | tcl8.5 | 328 | 17 | 24 | 0 | 287 |
| base | tcl8.5 | 328 | 16 | 82 | 1 | 229 |
| fixed | tcl8.4 | 286 | 1 | 3 | 0 | 282 |
| base | tcl8.4 | 286 | 1 | 3 | 0 | 282 |

The four remaining FALSE_POS on fixed (tcl9.0) are not E003 and not new: three are E002 for `catch {::tcl::chan::core create} e` (generic: the analyser reports arity errors inside `catch` for every command, e.g. `catch {string length}`), one is the older `tcl::chan::cat` row below. False E003 on the three classes: 0 on fixed, 57 on base (the 58th base false positive is the `tcl::chan::cat` row).

Per category and the full list: `results/SUMMARY.md` (regenerate with `scripts/analyse2.py results fixtures`), `results/changes.tsv`.

### Base to fixed: every changed cell (fixture x dialect), with verdict

Cells whose diagnostics differ between base and fixed. Rows with a verdict and reason for each are in `results/changes.tsv` (columns: fixture, dialect, base score, fixed score, verdict, reason, base diagnostics, fixed diagnostics, tclsh).

| dialect | improvement | regression | neutral |
|---|---|---|---|
| tcl8.6 | 59 | 38 | 13 |
| tcl9.0 | 60 | 37 | 13 |
| tcl9.1 (328) | 53 | 35 | 9 |
| tcl8.5 (328) | 5 | 62 | 5 |
| tcl8.4, Jim | 0 | 0 | 0 |

- **Improvements (tcl9.0, 60):** 57 false E003 removed on `create`/`new`/`info class instances`/`package require` variants, and 3 new true E002 for `Cls create` with no name.
- **Neutral (13):** 6 `oo::define`/`mixin` on a registry class lose the bogus base `W001 Unknown subcommand 'extra' for widget '::tcl::chan::core'` (tclsh ok both ways); 4 change `E002` to `E001` for a class called with no subcommand; 3 `destroy extra` keep E003 with a reworded message.
- **Regressions (tcl9.0, 37), by reason:**

| n | reason | really a regression? |
|---|---|---|
| 12 | base E003 was incidental: tclsh errors from runtime state or version (`create` twice on the same name, `create` after `destroy`, `destroy` the class then use it, `$o new` on an instance, `package require ... 7`, `[new] destroy` before `initialize`); neither binary models these | no (base was right for the wrong reason) |
| 12 | problem N1: wrong class subcommand lost its E003 | yes |
| 4 | problem N2: events extra constructor args | yes |
| 3 | problem N3: arity of a user method added to a registry class | yes |
| 3 | base E003 sat on the `create` call (the false positive); instance calls are unchecked on fixed (problem E1) | partly |
| 3 | E002 for `catch {Cls create} e` (analyser reports arity errors inside `catch` for any command) | no (by design) |

  On tcl8.5 every fixture errors in tclsh (no TclOO here), so base's E003 is a coincidental "agree"; the 62 "regressions" there are the same effect.

### LSP (settled diagnostics, 112 fixtures x tcl8.6 and tcl9.0, both binaries)

| binary | dialect | AGREE_CLEAN | AGREE_ERR | FALSE_POS | MISS |
|---|---|---|---|---|---|
| fixed | 8.6 | 63 | 15 | 1 | 33 |
| fixed | 9.0 | 63 | 15 | 1 | 33 |
| base | 8.6 | 43 | 19 | 21 | 29 |
| base | 9.0 | 43 | 19 | 21 | 29 |

LSP and CLI agree cell for cell (same codes at the same places, 0-based vs 1-based). The one fixed FALSE_POS is the older `tcl::chan::cat` row. Driver: `scripts/lsp_run.py` via `tcl_probe.py lsp diagnostics --settle`, a fresh workspace per fixture. Detail: `results/lsp-summary.txt`.

### Nearby rows (regression check)

378 rows x 3 arities x tcl8.6/9.0, base against fixed: 1,034 of 1,046 fixtures give byte-identical diagnostics in both dialects. The 12 differing cells are `tcl::chan::core`, `tcl::chan::events` and `tcl::transform::core` (too-many: E003 gone; too-few: E002 became E001). No other row changed. `results/cli-nearby-*.json`.

### Editor features (0-based LSP positions; `editor/ed*.tcl`, raw in `results/editor-raw.txt`, `results/editor2-raw.txt`)

| feature | fixed | base | verdict |
|---|---|---|---|
| hover on `::tcl::chan::events` (ed.tcl 5:12) | "TclOO base class for channel handlers that post events", usage `create objectName ?arg ...?`, subcommands create, destroy, new | old text, `tcl::chan::events objectName` | improvement |
| completion after `::tcl::chan::core ` (ed.tcl 9:18) | `create`, `destroy`, `new` | 2,112 global commands | improvement |
| completion on `$e ` for `[::tcl::chan::events create ::E1]` (ed.tcl 10:3, ed3.tcl 13:3) | `allow destroy disallow finalize initialize watch` (inherited core methods included) | 2,112 global commands | improvement |
| hover on `create` / `$e allow` / `$h watch` (ed.tcl 5:29, 6:4; ed3.tcl 8:5) | no hover | no hover | neutral (exposed, see E2) |
| definition of the class names (ed.tcl 5:12, 2:20) | none (registry class has no source location) | none | neutral |
| definition of user class `H` (ed.tcl 7:8) | 1:17 | 1:17 | neutral |
| completion on `$h ` for a user subclass of the events class (ed3.tcl 9:3) and `::hh ` (11:5) | `destroy`, `read` only; inherited `allow`, `watch`, ... missing | same | neutral (exposed, see E1) |

## Problems

### New with #3127

**N1. A wrong subcommand on a registry class is no longer reported when it has two or more extra args** (`allow_unknown_subcommands: true` in `virtchannel_class_spec`; a user-defined class gets W308 here).

`repros/p1-wrong-subcommand.tcl`:
```tcl
package require tcl::chan::core
::tcl::chan::core frobnicate a b
```
- fixed: no diagnostics (CLI tcl8.6/9.0 and LSP).
- base: `E003` CLI 2:30 (LSP 1:29), "expected at most 1, got 3". Accidental, but it was an error.
- tclsh 8.6.18 and 9.0.5: `unknown method "frobnicate": must be create, destroy or new`.
- Also silent on both binaries with one extra word (`::tcl::chan::core frobnicate`, `p1b-wrong-subcommand-noargs.tcl`, CLI 2:1, LSP 1:0). Control `p1c-user-class-control.tcl` (`oo::class create C {}` then `C frobnicate`) gets `W308` at CLI 2:3 on both binaries.
- 12 fixtures, 3 classes: `crea`, `Create`, `initialize`, `frobnicate a b` (`f-*-create-prefix`, `-upper-create`, `-method-on-class`, `-wrong-sub-args`).
- The class's real subcommand set is exactly `create`, `destroy`, `new` (tclsh's own message), which the spec already lists, so the permissive flag is not needed for subcommands.

**N2. Extra constructor args to `tcl::chan::events` are accepted.** The registry says `create objectName ?arg ...?` and `new ?arg ...?`; Tcllib's `events.tcl:40` has `constructor {} {...}`. (`core.tcl` and `transformcore.tcl` have no constructor, and tclsh accepts extras there, so `?arg ...?` is right for those two.)

`repros/p2-events-extra-args.tcl`:
```tcl
package require tcl::chan::events
set e [::tcl::chan::events create ::E1 extra]
set n [::tcl::chan::events new extra]
```
- fixed: only `W211` (hint) at CLI 2:5 and 3:5; LSP same at 1:4, 2:4.
- base: `E003` at CLI 2:35 and 3:32 (LSP 1:34, 2:31).
- tclsh 8.6.18 and 9.0.5: `wrong # args: should be "::tcl::chan::events create ::E1 extra"` (message shows `::tcl::chan::events create ::E1`) for line 2; line 3 would give `... should be "::tcl::chan::events new"`.
- 4 fixtures: `a-events-create2`, `-create3`, `-new1`, `-new2`.

**N3. Arity of a method added with `oo::define` on a registry class is no longer checked.**

`repros/p7-oo-define-method-arity.tcl`:
```tcl
package require tcl::chan::core
oo::define ::tcl::chan::core method extra {} {return 1}
set o [::tcl::chan::core new]
$o extra 1 2
```
- fixed: no diagnostics (CLI and LSP).
- base: `E003` CLI 4:1 "Too many arguments for 'o extra': expected at most 0, got 2" (LSP 3:0), plus a wrong `W001 Unknown subcommand 'extra' for widget '::tcl::chan::core'` at CLI 4:4 (LSP 3:3).
- tclsh: `wrong # args: should be "::oo::Obj22 extra"`.
- 3 fixtures (`e-core|events|xform-define-then-bad`). The W001 noise is gone on fixed, which is good; the E003 is lost.

### Exposed (in the claimed area, unchanged by #3127)

**E1. Instance methods of the three classes are not checked at all, and subclass instances inherit that.** The PR declares instance methods with arities (`initialize` 2 args, `finalize` 1, `watch` 2, ...) but sets `allow_unknown_methods: true`, and the declared arities never fire. Elsewhere in the registry only 3 other object-class specs set that flag to true (27 set it false).

`repros/p3-instance-unknown-method.tcl`:
```tcl
package require tcl::chan::events
set e [::tcl::chan::events create ::E1]
$e nosuch
$e watch ch
```
- fixed: no diagnostics.
- base: nothing on lines 3 and 4 either (its only error is the false E003 on line 2).
- tclsh 8.6.18/9.0.5: line 3 gives `unknown method "nosuch": must be allow, destroy, disallow, finalize, initialize or watch`; line 4 would give `wrong # args: should be "::oo::Obj... watch c requestmask"`.
- Control `p3b-user-class-control.tcl` (user class): `W308` at CLI 5:4 (LSP 4:3) and `E002` at 6:1 (LSP 5:0), same on both binaries.
- 42 `b-*` fixtures on tcl9.0 (unknown methods `nosuch`/`read`/`write`/`blocked`/`Allowance`/`Update`, wrong arity of `initialize`/`finalize`/`watch`/`destroy`).

`repros/p5-subclass-unknown.tcl` (`oo::class create H {superclass ::tcl::chan::events}`, `set h [H new]`, `$h nosuch`): no diagnostics on both binaries (CLI 4:4, LSP 3:4 would be W308 for a plain user class). tclsh: `unknown method "nosuch": must be allow, destroy, disallow, finalize, initialize or watch`. Completion on `$h ` offers `destroy` and `read` only (ed3.tcl 9:3), not the inherited `allow`/`watch`/....

**E2. No hover and no definition on instance methods or on the `create`/`new` word** (ed.tcl 5:29 and 6:4, 0-based); a plain user class does get method hover (ed2.tcl 7:4 gives `method ::U::hi`).

**E3. Transitive package require.** After `package require tcl::chan::events`, tclsh also has `::tcl::chan::core` (the events package requires it), but `::tcl::chan::core create ::O` gets W120 (`g-req-events-uses-core.tcl`, CLI 2:1). Warning only.

**E4. Missing package or class is only a warning.** `::tcl::chan::core create ::O` with no `package require` gets W120 (a warning, tclsh errors); `package require virtchannel_core` (a module name, not a package: tclsh says `can't find package virtchannel_core`) gets W120 on the next use, correctly; `package require tcl::chan::core 7` is not an error (tclsh says `can't find package tcl::chan::core 7`).

### Older (not from this area)

**O1. `tcl::chan::cat` with no arguments is a false E002.** Registry row in `rust/tcl-registry/src/commands/tcllib/channels_docs.rs:90` is `tcl::chan::cat chan...` at least 1; Tcllib's `virtchannel_base/cat.tcl:33` is `proc ::tcl::chan::cat {args}`.

`repros/p4-chan-cat-zero.tcl`:
```tcl
package require tcl::chan::cat
set c [tcl::chan::cat]
```
- CLI 2:8 `E002 Too few arguments for 'tcl::chan::cat': expected at least 1, got 0` (LSP 1:7); identical on base and fixed, tcl8.6 and 9.0. tclsh: exit 0.

**O2. `tcl diag a b c` is not file-independent** (above, `results/leak-check-all.json`): a diagnostic in one file can depend on another file given in the same run. Tooling note for anyone batching.

**O3. `package require tcl::oo` is accepted on 8.6**, where tclsh8.6 says `can't find package tcl::oo` (9.0 and 9.1 are fine); `g-req-tcl-oo.tcl`.

### By design, not problems

- E002 inside `catch {Cls create} e` fires for every command (`catch {string length}` too).
- `W120` instead of an error for a missing `package require`.
- 8.4 and Jim: `::tcl::chan::core` is `W002` "disabled in the active dialect profile (available in: Tcl 8.5, ...)" on both binaries, and `oo::class` is W002 for 8.4/8.5/Jim, consistent with other TclOO-based Tcllib rows (`::tcl::transform::identity`, `struct::queue`). On 8.5 the class is available (Tcllib 2.0 `core.tcl` needs `Tcl 8.5` plus the TclOO package; this machine's tclsh8.5 has none). Unchanged by #3127.

## Evidence in this directory

- `scripts/`: `build.sh`, `gen_fixtures.py`, `gen_nearby.py`, `run_oracle.py`, `run_hybrid.py` (the CLI run used for the numbers), `run_batch.py` and `leakcheck.py` (the contamination evidence), `lsp_run.py`, `lsp_all.sh`, `part1.py`, `repros.sh`, `editor.sh`, `editor2.sh`, `analyse.py` (first pass), `analyse2.py` (final tables), `analyse_lsp.py`.
- `fixtures/` (412 + manifest), `nearby/` (1,046), `part1/` (chunk 14's four cases, copied from `/home/user/audit/notes/3060/merged-3c98db1e/cases/`), `repros/` (p1 to p7, `leak/`), `editor/`.
- `results/`: `oracle.json`, `cli-fixed.json`, `cli-base.json` (clean runs), `hybrid-cache/` (raw per-run JSON), `cli-nearby-*.json`, `lsp-fixed.json`, `lsp-base.json`, `lsp-summary.txt`, `part1-*`, `repros.txt`, `repros-lsp-*.json`, `repro7-lsp-*.json`, `editor*-raw.txt`, `SUMMARY.md`, `changes.tsv`, `leak-check*.json`, `cli-batch-contaminated-*.json`, `build.log`, `shas.txt`.
- Third-party Tcllib 2.0 files used as the oracle and read, not copied: `/home/user/tcl-lsp/tmp/tcllib-2.0/modules/virtchannel_core/{core,events,transformcore,pkgIndex}.tcl`, `/home/user/tcl-lsp/tmp/tcllib-2.0/modules/virtchannel_base/cat.tcl`, `/home/user/tcl-lsp/tmp/tcllib-2.0/modules/virtchannel_transform/*.tcl`. Interpreters: `~/.local/bin/tclsh8.4` to `tclsh9.1`.
