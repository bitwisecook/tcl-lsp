# C221 command binding and W220 candidate receipt

The chunk 01 branch is `codex/2.2.8-01-2953`. Chunk 03 integrates the product regression, gates and replay in the single PR for #2953.

- `c87b3547b` failed the command-binding regression on `source lib.tcl`. The two lowered stores were both treated as trusted.
- `9c1b6de36` passes the same regression. Direct, substituted and aliased `source` and native `load` mark both procedure stores as possibly rebound. A procedure shadowing `source`, a package-only load and no load retain their previous results. The positioned invocation replay carries the new fact into the existing CFG binding-site projection.
- `b53aca445` failed the W220 regression on the unread source. The shared analyser emitted a dead-store hint even though the store's resolved command might itself have side effects.
- `7659aabf1` passed all 27 W220 unit tests, including the package-only and no-source positive controls. W220 now reads the same `rebound_command_bindings` site fact as O126.
- `make codegen` and `cargo xtask registry-axes` passed on `9c1b6de36` without generating changes. The SpecTcl reference check passed in regeneration mode. Its one-line trait entry is in `c465226ca`.

## Reproducing the compiler checks

From a worktree with the project's normal local dependencies:

```sh
source scripts/dev/agent-build-env.sh
cargo test --locked -p tcl-compiler --lib external_file_execution_changes_the_binding_at_procedure_entry
cargo test --locked -p tcl-compiler --lib w220
cargo test --locked -p tcl-spec-studio --test reference_doc
```

## Relative workspace source control

The workspace index links a relative source path against the document directory. Tcl evaluates the same path against its runtime working directory. A successful index lookup alone cannot establish that the indexed library is the runtime target.

```sh
cd repros/rebound
tclsh "$PWD/../control/main.tcl"
```

With that working directory, even though the entry script is the ordinary-library control, Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 all print `1`, `2`, `2` on separate lines. The maintainer instructed 01 to keep C221 open for a separate workspace proof.

## Fresh product replay

Built the CLI and LSP from `c465226ca` in the isolated chunk 01 worktree. All
30 diagnostic probes used `tcl_probe.py --require-fresh`, with
`--show-suppressed` for CLI and `--settle` for LSP, on Tcl profiles 8.4, 8.5,
8.6, 9.0 and 9.1. Both products show zero W220 diagnostics in both sourced
fixtures and one W220 in the no-source control.

The no-source control is:

```tcl
proc p {} {set s 1; set s 2; puts $s}
p
```

For each profile, ran `tcl opt --profile full --dialect tcl<release> main.tcl`
and compared the original and rewrite on the profile's manifest-pinned
interpreter. Tested both direct execution and a wrapper
`puts [list [catch {source main.tcl} result] $result]` from the fixture directory,
reusing the same file name for original and rewrite. All 15 cells matched on
stdout, stderr, exit status, Tcl completion and result.

| Fixture | stdout | First store in the rewrite |
| --- | --- | --- |
| rebound | `1`, `2`, `2`, on separate lines | Retained |
| ordinary library | `2` | Retained |
| no source | `2` | Removed |


## Native workspace controls

Each test below ran with the same deliberately different working directory,
`repros/rebound`. The script path given to Tcl was absolute. Tcl 8.4.20,
8.5.19, 8.6.18, 9.0.5 and 9.1.0 agreed, with exit status 0 and empty stderr.

| Case | Entry and library | Stdout |
| --- | --- | --- |
| Absolute ordinary | Source an absolute path to a library containing only `proc peek {} {upvar 1 s v; puts $v}` | `2` |
| Absolute immediate rebind | Same call shape, library from `repros/rebound` | `1`, `2`, `2` |
| Absolute delayed rebind | Ordinary library also defines `setup`, which replaces `::set`. The entry invokes `setup` before `p`. | `1`, `2`, `2` |
| Relative cwd | Start the ordinary script with `source lib.tcl` from the rebound directory | `1`, `2`, `2` |
| Incoming workspace driver | Incoming driver uses `trace add execution set enter observe` to print the values written to `s`, then sources the absolute ordinary entry | `1`, `2`, `2` |

The delayed control uses this extra declaration:

```tcl
proc setup {} {
    rename ::set ::original_set
    proc ::set {name value} {
        puts $value
        uplevel 1 [list ::original_set $name $value]
    }
}
```

A separate path-identity test put `outer/alias` through a symbolic link to
`dest/sub`. Given the absolute `outer/alias/../lib.tcl` operand, Tcl 8.4.20
loads `outer/lib.tcl`, while Tcl 8.5.19 through 9.1.0 and the host filesystem
resolve `dest/lib.tcl`. A stable source proof must decline parent traversal
in the operand rather than assume the host's interpretation.


## Workspace candidate at `326248d21`

The fail-first compiler control at `3e1df4d30` marked both stores as
possibly rebound even when the absolute library was ordinary. The candidate
preserves both builtin identities in that control. It remains conservative
when the library rebinds immediately or through a later call, and when the
absolute operand traverses a parent directory.

All four focused tests pass on the candidate:

- Compiler `a_proven_absolute_source_preserves_unrelated_typed_bindings`.
- CLI `diag_uses_the_current_absolute_source_for_dead_store_checks`.
- CLI `diag_workspace_requires_an_entry_for_source_binding_evidence`.
- Settled editor `w220_requires_current_disk_evidence_for_an_absolute_source`.
  This covers an unsaved buffer, a later disk change under the open buffer,
  and addition and removal of a workspace trace driver.

[The portable replay](workspace-replay.py) reproduced 25 native outcomes and
40 fresh CLI and settled-editor checks. The 10 absolute ordinary product
rows restore exactly one W220 for the overwritten first store. The 30
immediate-rebind, delayed-rebind and relative-cwd rows report zero W220.
[Raw matrix](workspace-candidate-326248d21.tsv)

The same candidate also passed all 27 W220 compiler unit tests, both
computed-source CLI tests, and 23 settled LSP tests for W220, watched
files, persisted indexing, and deleted rename targets.

Chunk 03’s integration review found one additional case after this
candidate replay. Tcl treats `hello::` as a distinct name and may
autoload it even when `hello` is declared. The autoload body can
replace the builtin store. The integration branch pins that witness in
`88fe15b6a` and tightens its source-certificate comparison in
`f9d9813e2` to the declared name or its unambiguous global form.

Run the portable replay from the audit worktree after building the candidate
or merged `rust` products in a separate worktree.

```sh
python3 notes/release-2.2.8/c221/workspace-replay.py \
  --repo /path/to/product-worktree --tcl-bin-dir /path/to/pinned-tcl-bin
```

The combined integration and clean merged replay are tracked in
[chunk 03’s #2953 receipt](../../2953/chunk03/README.md).

## Pre-source store on procedure re-entry

Two historical optimiser controls expected deletion when the source call
was later in the procedure. On that first invocation the file cannot
have installed a write trace before the store runs. The unread file can,
however, rename the builtin and invoke the same procedure again. On
the second invocation both stores have observable dispatch effects.

The [re-entry witness](repros/reentry/) runs on the same five pinned Tcl
releases. Both the original and the fresh `326248d21` full optimiser
rewrite print `0` and `1`, exit 0 and produce empty stderr. The
deliberately edited control omitting the first store prints only `1`
on every release. [Raw table](repros/reentry/replay.tsv)

The exact #3217 CI highlighted both historical assertions. The other
failed test compares the SpecTcl draft of `upvar` to the shipped
registry. The draft should declare the new preservation trait, which
the parity test compares twice. The two jobs' artifact-upload failures
follow the earlier test failures.
