# #2953 / C221 optimiser integration

The product regression at `4a49c9e88`, based on `rust` `fdeecbe76`, was red on pinned Tcl 8.4.20. `full` removed `set s 1` and the sourced replacement for `set` printed `2`, `2` in place of `1`, `2`, `2`. See `fail-first.log`. The baseline diagnostic was checked on all five pinned dialects with `tcl_probe.py diag --show-suppressed --require-fresh`.

The integration branch merges chunk 01's binding checkpoint `9c1b6de36`. It supplies the existing CFG `rebound_command_bindings` guard that protects the original store. Both audited libraries are unread by `tcl opt`, so both keep the store. The CLI test also retains the pre-existing optimisation controls without a `source`.

See [exact fixtures](../../release-2.2.8/c221/README.md). For stdout, stderr, exit and Tcl completion code/result, use the chunk 03 [replay script](../../3198/chunk03/replay.py) and pass `notes/release-2.2.8/c221/repros/{rebound,control}/main.tcl` as the fixtures.

On `8b8c01360`, the clean CLI candidate matched all **50/50** outcome comparisons (two libraries × five profiles × five pinned Tcl patches). The baseline matched **40/50**, with all ten failures in `full` and `aggressive` with the rebound library. The focused CLI regression and the no-source optimisation control passed. The next integration head, `977289c03`, also adds 01's W220 guard and diagnostic regression.

On `c29d927f6`, the optimiser still matched **50/50** comparisons. The fresh CLI diagnostic replay matched **20/20** W220 expectations: no warning in either sourced library fixture, one warning in each package-only and no-source control on all five Tcl dialects. The workspace read-and-prove control remains open with chunk 01 under A01.66. A relative `source lib.tcl` is resolved against Tcl's runtime working directory and remains conservative.

The settled LSP matched the same **20/20** W220 expectations on `c29d927f6`. Both CLI and server probes used `--require-fresh`.

Independent review of the workspace proof found a necessary control. If an absolute library only declares `setup`, the load itself is harmless, but executing `setup` can still replace `::set`. The example below prints `1`, `2`, `2` on each pinned Tcl. Chunk 01 is adding the corresponding effect and workspace test under Q03.10.

```tcl
# lib.tcl
proc setup {} {
    rename ::set ::original_set
    proc ::set {name value} {
        puts $value
        uplevel 1 [list ::original_set $name $value]
    }
}
```

```tcl
# main.tcl (use the library's actual absolute path)
source /absolute/lib.tcl
setup
proc p {} {set s 1; set s 2; puts $s}
p
```

The workspace integration `f5e4dee69` matched **30/30** fresh diagnostic probes. On each pinned dialect both CLI and settled LSP regained W220 for the proven ordinary absolute source and kept it absent for both immediate and delayed rebinding. All **125/125** optimiser comparisons matched across the same three cases plus both relative-source controls. The workspace proof is scoped to a source-entry fact. Single-file `tcl opt` keeps the store even for an ordinary absolute source it does not certify.

A command literal ending in `::` can name the empty command in a namespace. The compiler's previous qualified-name normalisation collapsed `hello::` to the declaration `hello`, despite Tcl dispatching the distinct spelling and running the registered `auto_index(hello::)` script. The fail-first CLI test reported W220 on the observable store. The exact comparison in `f9d9813e2` fixes that regression and retains the ordinary and delayed-rebinding controls. The fresh CLI matched **20/20** workspace W220 expectations with the added case. All **150/150** pinned Tcl rewrite outcomes matched on the exact head (four absolute fixtures and two relative fixtures × five Tcl versions × five profiles).

The rebuilt LSP on `f9d9813e2` matched all **20/20** settled workspace diagnostics, including the trailing-separator case on all five Tcl dialects. The focused disk-change test `w220_requires_current_disk_evidence_for_an_absolute_source` passed. `make rust-check` and `make prep-pr` passed. [PR #3217](https://github.com/bitwisecook/tcl-lsp/pull/3217) is based on `602becf29` and keeps #2953 open for the clean merge replay.

## Exact workspace fixtures

The [templates](workspace-repros/) reproduce the four absolute-source cases. Copy each pair into a scratch directory and replace `@LIBRARY@` in `main.tcl.in` with the absolute path of its copied `lib.tcl`, writing the result as `main.tcl`. Use a scratch path without spaces for the unbraced `trailing` case. For W220, expect one diagnostic for `ordinary` and zero for the other three cases in fresh CLI diagnostics and settled LSP diagnostics on each pinned dialect. For the 150-cell optimiser replay, pass the four generated `main.tcl` paths and the two archived relative `main.tcl` paths above to the replay script with `--batch`.

Chunk 01's [portable workspace runner](../../release-2.2.8/c221/workspace-replay.py) also passed on `f9d9813e2`: 25 native outcomes and 40 fresh CLI and settled LSP diagnostic rows, including the relative-source working-directory control and the incoming absolute-source driver. See `portable-workspace-f9d9813e2.log`.

The [compatibility fixtures](compatibility/) put a C351 selected-frame tailcall alias in an unread source. C221's existing typed-store guard preserves the earlier store in the read probe, and the write probe preserves the subsequent variable read. Both match **50/50** pinned Tcl comparisons on `f9d9813e2`. The two candidate branches merge without conflicts. C221 preserves the command binding table used by C351 for module-defined aliases.

CI on `f9d9813e2` found two old assertions that expected a store overwritten before `source` to disappear. The [reentry fixture](reentry/) shows why the store is observable: the source rebinds `set` and calls the procedure again. Each pinned Tcl prints `0`, `1` natively. `full` from the pre-C221 control `ec9c6a626` prints only `1`. The follow-up `460755943` replaces the old source-before visibility assumption with this runtime regression, retains dead-store controls without a source, and adds the existing binding-preservation trait to the matching SpecTcl `upvar` example. The compiler implementation and workspace proof remain the same.

The [incoming-source templates](incoming-source/) add an otherwise ordinary absolute-source requester and a driver that installs an execution trace first. Substitute each case's absolute paths for `@LIBRARY@` and `@MAIN@`. Direct, bracket, array-index, and quoted-expression driver forms each print `1`, `2`, `2` on all five pinned Tcl versions. The braced literal expression driver prints nothing. Expect W220 in `ordinary` and `literal`, and no W220 on `main.tcl` in the four cases where the driver sources it. The fail-first scanner test at `562fa275d` recorded zero source edges for its bracket substitutions. The follow-ups use the signature scanner for dormant LSP files, the shared analyser source handler for CLI inputs, and expression token boundaries for their quoted or braced operands.

The [procedure driver](incoming-source/procedure/) checks a source executed by a deferred procedure body. Native Tcl prints `1`, `2`, `2` on all five pinned patches. The fresh settled LSP on `e25e3730c` reported W220 at LSP 1:15. The inherited-entry query at `f94de7b80` consumes the existing analyser source walk so these bodies are covered without changing signature queries for ordinary indexing. The literal check uses the written operand and rejects a computed path even if the analyser can fold it for navigation. The shared expression token fix still distinguishes quoted and braced operands for the analyser walk.

On `f94de7b80`, the original six C221 fixtures, both compatibility fixtures, and the source-reentry fixture matched **225/225** rewrite outcomes (five profiles and five pinned Tcl releases). The incoming-source matrix matched **35/35** fresh CLI and **35/35** fresh settled LSP W220 expectations. Ordinary and inert-literal controls retained the diagnostic. Direct, substituted, array-index, quoted-expression and procedure-driver cases suppressed the invalid warning. The focused CLI and disk-evidence LSP tests passed. Exact code review completed with no findings; both earlier threads were resolved with evidence.

### Final checkpoint on the existing PR

Independent fresh probes on synced `78c3e0c04` confirmed that both a source alias and a stored `eval` script could enter the requester without an indexed source edge. Each incorrectly reported W220 across all five pinned Tcl dialects. [Exact CLI baseline](incoming-source/baseline-78c3e0c04/README.md).

The two hosts now require a closed workspace with the requester and one distinct admitted dependency. The compiler still checks the literal absolute source and the peer's binding effects. With a third admitted script the source-based W220 refinement is withheld. The watcher also marks deleted open buffers before awaiting the Salsa source-proof epoch update, and invalidates the epoch before reindexing.

[PR #3217](https://github.com/bitwisecook/tcl-lsp/pull/3217) publishes `25a0af5af29c21111ebbc15fa6d665c8f8a0a608` on `rust` `db753102c`. Chunk 01's [exact checkpoint receipts](../../release-2.2.8/c221/final-entry-25a0af5af/README.md) establish both local gates, 45 native runs, 90 fresh CLI and LSP rows, seven watched-delete tests and the source-evidence end-to-end test. Chunk 03 independently checked the shared closure and verified the publication was a fast-forward with current mainline contained. The exact review completed cleanly and all three previous threads are resolved. [Exact CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50660643704) and the clean merged replay remain pending.

[Clean verification on merged `rust` `294af8a9d`](merged-294af8a9d/) matched **225/225** pinned rewrite outcomes, **45/45** native workspace runs and **100/100** fresh CLI and settled LSP diagnostic checks, including the distinct trailing namespace separator. All seven watched-delete tests and the source-evidence end-to-end regression passed.
