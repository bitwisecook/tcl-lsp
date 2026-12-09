# #2596 — group 14

Owner: group 14 agent. Fresh debug server from rust 79857da2 (+ #2584 lens-only change), LSP 0-based.

exact.tcl (the issue's oracle program, `puts [[Kid new] greet]`; tclsh 8.6.18 / 9.0.5 print `kid>b`):
References at Kid's `method greet` (5:11) → declaration only. Rename to `hello` edits 1:11 and 5:11 only.
variable-receiver.tcl (`set k [Kid new]; puts [$k greet]`): references include 8:9.
constructor-receiver.tcl (`puts [[Solo new] greet]`, no `next` at all): references → declaration only.

The gap is the constructor-substitution receiver `[Cls new] m` / `[Cls create x] m`, not `next`. It lives in
the same `scan_obj_method_region` Cmd-kind receiver branch that group 4 is extending for #2599
(`[self class] m`, `[info object class $o] m`). Waiting for that PR to land on rust before changing it.

## 2026-12-09 — fix ready on top of #2797 (local branch claude/group14-2596, base 7c562c2f)

Fresh debug server, LSP 0-based. Programs and three-release oracle in this directory (`oracle.txt`: 8.6.18, 9.0.5
and 9.1.0 agree before and after every rename).

Owner: the receiver resolver definition, references, rename, hover and the lens already share
(`definition::receiver_instance_class_at` / `receiver_method_bucket`), plus the call-site scan's
`CommandReceivers` (`references::dispatch_receivers` / `direct_object_method_span`). A constructor substitution
`[C new …]` / `[C create NAME …]` is an instance receiver exactly when `set v [C new]; $v m` would be:

- `C` resolves through #2797's `class_object_command` (namespace and explicit-import aware), generalised to
  `class_command_among` so the consumer scan can admit the family classes the server proved exist elsewhere.
- the word must be a manufacturer the class's command still exports. The analyser's
  `class_manufacturer_method` / `class_definer_grammar` / `metaclass_def` moved onto `AnalysisResult` (the
  analyser now delegates), so the LSP reads the same registry grammar plus `self export` / `self unexport`
  facts. A workspace-only class uses the analyser's own oracle rule (any registry manufacturer word).
- pure consumers: the scan's family set always carries the target class, and the server's cursor tier
  (`method_target_with_access_in_workspace`) gains `workspace_constructed_class`, sharing the lexical and import
  tiers of `workspace_classmethod_class`.
- a text pre-filter (`follows_a_substitution`) keeps the scan's early exit for documents with no `] method`.

References keep the existing override-family contract (pinned by `cross_file_method_references_span_override_family`):
`[Kid new] greet` counts for `Base::greet` as `$k greet` on a `Kid` already does.

Red first: `red-e2e-same-file.txt` (both same-file e2e, `left: {}`), `red-e2e-cross-file.txt` (source stashed to
7c562c2f: only `$k greet`). Green: `green-probe.txt` (fresh server; lenses agree with references in every row).

Suites (one Cargo command at a time): tcl-compiler 10,528 passed; tcl-lsp-core 3,712 passed; tcl-lsp-server 2,487
passed; 0 failed.

Pre-existing, separate: prepareRename answers null at a call site whose method is inherited (`set v [Kid new];
$v greet`, greet on Base), and at any pure-consumer call site; the rename itself edits correctly.

Waiting on #2797 (group 4): its head 7c562c2f has no Codex review after the 189e8377 fix. The #2596 commit is
rebased onto rust and opened as its own PR once #2797 merges.

Gates on commit 4a3a986c (pushed as claude/group14-2596, no PR yet): `cargo test -p tcl-compiler` 10,528 passed;
`cargo test -p tcl-lsp-core` 3,712 passed; `cargo test -p tcl-lsp-server` 2,487 passed (0 failed, run one at a
time on the final tree); `make rust-check` exit 0 (two `too_many_lines` hits fixed first: the analyser keeps a
one-line `metaclass_def` delegate, and the cursor tier's two instance arms became
`receiver_instance_class_in_workspace`); `make prep-pr` exit 0, no generated-file drift.
When #2797 merges: merge origin/rust into the branch (no rebase or force), rerun the gates, open the PR.

## 2026-12-09 10:08Z — PR #2890

Merges paused at user request (auto-merge off since 10:04Z). Rather than wait for #2797 to merge, opened
https://github.com/bitwisecook/tcl-lsp/pull/2890 into rust at 4a3a986c, stacked on #2797. `git merge origin/rust`
on the branch was a no-op: #2797's head 7c562c2f already merged the rust tip c15ee09e, so the gates recorded above
cover the exact PR head. CI only runs for PRs into rust, so the PR targets rust rather than #2797's branch.
Until #2797 merges, its three commits also show in #2890's diff. Merge #2797 first. No auto-merge.

## 2026-12-09 10:40Z — Codex review of 4a3a986c: two findings, fixed in 4022de73 (+ fmt 131f0df5)

- P1 (references.rs:4232): a pure-consumer document resolved `[Kid new]` against its own classes plus the target
  family only, so inside `namespace eval other` a third file's `::other::Kid` was invisible and the call fell back
  to `::Kid`; rename then rewrote it. Oracle (codex/oracle.txt): a+c+b print `b o` on 8.6.18/9.0.5/9.1.0, before
  and after the correct rename; renaming the `other` call too fails with `unknown method "hello"`. Fix:
  `obj_method_call_sites` takes a `workspace_class` predicate (server: index `all_class_qnames`, once per request,
  only when there are consumer documents), carried on `ObjMethodScan` to `direct_object_method_span`.
- P2 (references.rs:3610): `follows_a_substitution` trimmed only spaces/tabs, so `[Kid new] \<newline> greet` was
  never scanned. Now any run of whitespace and backslashes counts (conservative pre-filter).
- Red (codex/red-e2e.txt): continuation `left: {}`; consumer `left` = {(0,16),(2,20)} vs right {(0,16)}.
  Green (codex/green-e2e.txt): 8/8 #2596 e2e pass. Fresh probe (codex/green-probe-disk.txt): Base::greet → b 0:16
  only; ::other::Kid::greet → b 2:20 only; rename edits a 1:11 and b 0:16 only; continuation lens 1 = refs.
- Gates on 131f0df5: `cargo test -p tcl-lsp-core` 3,712 passed; `cargo test -p tcl-lsp-server` 2,489 passed
  (0 failed); `make rust-check` exit 0 (first run failed on rustfmt of the new test only, fixed in 131f0df5);
  `make prep-pr` exit 0. tcl-compiler untouched since 4a3a986c.
- Threads answered and resolved; `@codex review` requested for 131f0df5.
- Not fixed here, recorded as C200: a document that declares the class still resolves receivers against its own
  classes (codex/definer-probe.txt), the same as the existing class-object receiver (codex/selfm-probe.txt).
  Probe-only quirks with --also-open reproduce with the pre-existing `$k` receiver too (codex/xfk, ao).

## 2026-12-09 11:14Z — Codex review of 131f0df5: two P1s, fixed in d8e22731 (+ clippy alias 28e6e67f)

- P1 (object_methods.rs:119, thread 4855218411): the consumer's workspace predicate knew only classes, so a
  `proc ::other::Kid {args} { return [Actual new] }` in another file did not shadow `::Kid` inside
  `namespace eval other`. Oracle (codex/oracle.txt, codex/round2/procshadow): `b a` on 8.6.18/9.0.5/9.1.0 before and
  after the correct rename. Fix: the oracle reports `WorkspaceCommand::{Class, Other}`; `Other` from the new
  `WorkspaceIndex::workspace_command_names` (procs, import/alias/rename links).
- P1 (definition.rs, thread 4855218393): a document that declares `::Kid` matched `[Kid new]` inside its own
  `namespace eval other` to `::Kid` even when another file defines `::other::Kid` (codex/round2/mixed: `k o`).
  Fix: one resolver, `constructed_class_among`, walks `command_resolution_candidates`. With workspace knowledge
  (server cursor tier, pure-consumer scan) the first candidate defined anywhere wins and must be a class; the cursor
  tier abstains for a class the document itself declares. Without it (single-document references / rename / lens /
  call hierarchy) only the first candidate is settled, so a head that would fall back to the global class is left
  out. `class_command_among` removed.
- Red (codex/round2/red2-e2e.txt): procs test `left` {(0,16),(2,20)} vs {(0,16)}; mixed test `left`
  {(3,16),(5,20)} vs {(3,16)}. Green (codex/round2/green2-e2e.txt): 10/10 #2596 e2e.
- Gates (codex/round2/gates-28e6e67f.txt): `cargo test -p tcl-lsp-core` 3,712 passed (d8e22731);
  `cargo test -p tcl-lsp-server --no-fail-fast` 2,491 passed, 0 failed (28e6e67f code); `make rust-check` exit 0
  after the `WorkspaceCommands` alias (first run on d8e22731 failed clippy type_complexity x3); `make prep-pr` exit 0.
- Flaky, unrelated: `tests::watched_delete_cancels_queued_live_source_publications_1854` failed once under load on
  d8e22731 ("the dialect publisher must reject the orphan", 5 s timeout); 5/5 in isolation and passed in the full run.
- Threads answered and resolved; `@codex review` requested 11:14Z on 28e6e67f. PR body updated. No merge, no auto-merge.
- C200 narrowed: constructor receivers now follow the first-candidate rule; still open for class-object
  (`Kid make` on a `self method`) and classmethod receivers in a declaring document.

## 2026-12-09 11:35Z — Codex review of 28e6e67f: one P2, fixed in 1dca886a; rust merged in (29c8cf04)

- P2 (definition.rs:1727, thread 4855616961): a class whose own object answers the manufacturer (`self method new {}
  { return [Actual new] }`) still had `[Kid new] greet` credited to `Kid::greet`. Oracle (codex/r3/oracle.txt):
  self method, `oo::objdefine Kid method new`, a metaclass `method new`, `self mixin M` (M has `new`) and a class-side
  filter all print `a a` on 8.6.18/9.0.5/9.1.0; controls: a superclass's `self method new` is not inherited (`k k`),
  and `self method create` leaves `new` alone (`a k`). Before (codex/r3/before-probe.txt): every program listed both
  the substitution call and `$k greet`.
- Fix at the shared owner: `AnalysisResult::class_manufacturer_method` returns None when `class_object_may_answer`
  (own self method / inherited classmethod, objdefine record, metaclass chain method, any class-side mixin or
  filter); `metaclass_chain_declares_method` moved from the Analyser onto `AnalysisResult` (one walk,
  `class_chain_any`). Workspace oracle takes the manufacturer word; `WorkspaceIndex::class_object_may_answer`
  (class-side dispatch chain + workspace metaclass) and `classes_answering_manufacturers` feed the consumer scan.
- Red (codex/r3/red-e2e.txt): the 3 new e2e fail; green (codex/r3/green-e2e.txt): 13/13 #2596 e2e pass.
- Not fixed here: `set k [Kid new]; $k greet` still types `$k` as Kid (lattice path) — C204.
- #2797 merged at ed2a1253; merged origin/rust (no rebase) at 29c8cf04, clean. Full gates running on 29c8cf04.
