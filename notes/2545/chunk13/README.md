# #2545 C24 and C25 baseline

The product is a fresh `3cc1251de` build with `cargo build --locked -p tcl-cli
-p tcl-vm-cli --bin tcl --bin tclvm`. Reference outputs use Tcl 8.4.20,
8.5.19, 8.6.18, 9.0.5 and 9.1.0. [Native controls](summary.txt)
[Fresh product outputs](product-baseline.txt)

C24's codegen availability is already on `rust` via #2875. `array for`
invokes the public command on 8.5 and the public replacement on 8.6. Only
Tcl 9.0 and 9.1 invoke its internal implementation. Both TclVM and tclsh
fail on 8.4–8.6 and succeed on 9.0–9.1. The 8.x runtime diagnostic's
available-member list still differs, and the 8.4 and 8.5 messages have
legacy wording in C Tcl. The runtime rows remain with chunk 11.

C25's valid lists and Tcl 8.4 syntax rejection agree. For missing first
or second variable in 8.5–9.1, the product emits the enclosing `set` in
place of the nested `list` at top level and in a compiled procedure. The
native procedure shows the inner list and then the procedure frame. Native
Tcl 8.5 expands the first list before reading the second variable. Tcl
8.6 onward read both variables first in compiled procedure bytecode.

At candidate `5894798c6`, the source stamp covers both variable reads and
`listConcat`. Tcl 8.5 takes the existing ordinary expansion path to validate
the first list before the following read. Both release-order and nested-frame
regressions pass. Fresh TclVM matched all 25 direct executions of the reported
case, second-variable, compiled procedure, valid list and Tcl 8.4 syntax
controls against the five pins. [Red regression](product-red.log)
[Candidate executions](product-candidate.txt)

Run the pinned TclVM comparison from this directory.

```sh
python3 ../../3009/chunk13/replay.py 2545 /path/to/tclvm --reference /path/to/reference-bin
```

This adds all five expansion-order controls to the 25 original direct comparisons. All 30 matched on `5894798c6`.

[PR #3065](https://github.com/bitwisecook/tcl-lsp/pull/3065) is open at
`bf70d57c6897a8f19f344dfbd6de5f26a1d9fbde`, synced to `rust` `e48bf4fc3`.
`make rust-check` passed at `5894798c6`. `make prep-pr` passed at
`bf70d57c6` with all 30 smoke tests. Review, exact-head CI and clean merged
replay are pending.

## 20:05Z check-in handoff

On `d3c1a9239a0e64fff93252725037bfde7983ab3c`, `rust-check` passed and `prep-pr` hit `ENOSPC` during smoke compilation. The failed generated target was cleared. The published #3065 head `bf70d57c6` has all eight required CI checks green. Merge current `rust` into the sync branch, complete the local gates with a clean target, then fast-forward the existing PR branch. The VM rows remain with chunk 11.

[Gate logs and additional receipts](handoff-evidence/)

## 20 December resync

[PR #3065](https://github.com/bitwisecook/tcl-lsp/pull/3065) is at
`fa8728576` with `rust` `fdeecbe762` merged. Both local gates passed, including
all 30 smoke tests. Fresh TclVM matched all 30 pinned Tcl executions.
Both focused CLI regressions passed and all five CLI probes were fresh.
C25 awaits clean merged replay. C24 was verified on earlier merged `rust`.
[Exact-head evidence](resume-fa872857/)

The fresh compiler on `ab898a89a` repeated the C24 bytecode comparison
against the pinned Tcl 8.5 and 8.6 procedure disassemblies. After
normalising literal pool indices and PCs, Tcl 8.5 matched all six
instructions ending in `invokeStk1 5`, and Tcl 8.6 matched all seven
ending in `invokeReplace 5 1` with the public `::array` replacement.
[Normalised disassembly](array-for-layout-current.txt)
