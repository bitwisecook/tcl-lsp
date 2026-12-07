The optional compiler cache was enabled after `sccache --version`. Two Rust shards on #2760 then failed while Cargo probed `rustc -vV`, because cache server startup hit a GitHub storage egress limit. Run that compiler metadata request with a 30-second bound before exporting the wrapper. A failed check lets the existing job build and test with `rustc` directly. Apply the same rule to the other two jobs that opt into the cache after an optional setup.

| Finding | Reproduced | Oracle | Test fails before fix | Repro after fix matches | Differential |
| --- | --- | --- | --- | --- | --- |
| C85 | Yes. Jobs 146752079030 and 146752079226 failed at `sccache rustc -vV` with `ServerBusy`. | A fixture returns a successful client version and the same startup error for the compiler request. | Yes. The original workflow enabled the wrapper in the egress case. | Yes. The workflow enables healthy caches and continues uncached for egress and failed setup. | N/A. CI command selection. |

- Ran `bash scripts/dev/test-rust-tests-runner.sh` before and after the patch on the current `rust` base.
- Ran `make check-rust-tests-runner check-rust-tests-paths check-lsp-e2e-paths check-pr-gate-path check-spectcl-compat-paths`.
- The original CI retry passed when the backend became available. The new startup probe covers this failure before build and test selection. A subsequent daemon restart remains a separate failure mode.

- The desktop partition lifecycle, exact-once schedule, and metadata contracts passed. `bash -n` and workflow YAML parsing also passed.
- `cargo fmt --all`, strict workspace Clippy, and `CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu make NPROC=1 prep-pr` passed. This change touches workflow and shell files.

[Original CI run](https://github.com/bitwisecook/tcl-lsp/actions/runs/47854525142/attempts/1)

PR #2764 merged into `rust` as `8915f618ae894d329716ac43737bd78c2d749936`. Its parent is the reviewed `f0205543a631fda64ad527afec3c02fc04123a66`. All 33 executed PR checks passed. The review reported zero findings.
