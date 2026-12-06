Addresses the regexp portion of #2177. In the reported subject `a𝄞b`, Tcl 8.4/8.5 locate `b` at 5 and Tcl 8.6 at 3. The VM and standalone runtime locate it at 2 before this change. A literal supplementary pattern and a bracket class containing that pattern also consume different numbers of units. Translating only the returned positions would leave match iteration and captures wrong.

The shared command core projects pattern and subject into the release's indexed units before running the shared ARE engine. Start offsets, all-match advancement, capture boundaries and materialisation use those same units. The VM carries lossless Tcl text through the command adapter. Constant analysis separates the scalar and indexed compiled-pattern cache entries and advances the regexp route revision.

| Issue | Reproduced | Interpreter verdict | Test fails before fix | Repro after fix matches expected | Differential check |
| --- | --- | --- | --- | --- | --- |
| #2177, regexp portion | Yes | Tcl 8.4/8.5 use legacy byte units, Tcl 8.6 uses UTF-16 units, Tcl 9 uses scalars | Yes, the fresh VM reports `{2 2}` where Tcl 8.4 expects `{5 5}` | Yes, 11 comparisons each in the VM and standalone runtime | Pass, five original/optimised Tcl script pairs |

Pinned interpreters were Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0. Replays compared stdout, stderr and exit status. Controls include ASCII, BMP text, missing matches, capture variables, zero-width and bracket-class matches, numeric start positions and isolated Tcl 8.6 surrogate units.

- `cargo test -q -p tcl-cmd-core`, `cargo test -q -p tcl-regex`, `cargo test -q -p tcl-registry` and `cargo test -q -p tcl-vm`
- `cargo test --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime`
- `cargo build -q -p tcl-cli -p tcl-vm-cli` and `cargo build --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --example run_script`
- `tclvm --tcl-version VERSION FILE` and `run_script --quiet --tcl-version VERSION FILE`, each paired with the pinned Tcl interpreter
- `tcl opt --profile full --dialect DIALECT FILE` and paired pinned Tcl runs of the original and emitted scripts
- `cargo fmt --all`, strict workspace and standalone Clippy, and `make NPROC=1 prep-pr`

The issue remains open for release-specific string replacement and related string comparison cases. The separate `regsub -start` grammar and addressing follow-up remains tracked.
