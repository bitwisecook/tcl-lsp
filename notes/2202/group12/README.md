# #2202 group 12 evidence (2026-12-08)

Oracles: pinned 8.4.20 8.5.19 8.6.18 9.0.5 9.1.0 (`make ensure-tcl-deps`), plus 9.0.4 and 9.1b0
built from SourceForge sources (oracle-source-sha256.txt), static, `--prefix=/home/user/oracles/inst-*`.
Baseline: rust 79857da2 debug `tclvm`, `tcl-fuzz`.

Differential (`diffrel.sh <tclvm> <script> <out> [releases]`, stdout/stderr/exit per release):
differential-status.tsv. crash.tcl: 8.4-8.6 exit 1 identical in VM; C 9.0.4/9.0.5/9.1b0/9.1.0
SIGSEGV (exit 139), VM prints `1+-2` exit 0 (memory-safe; not a VM target). nearby.tcl: all
seven releases identical (9.x: `-exact p 1.2+x` conflict, `-exact p 1.3+x` -> 1.3).

Test first: `cargo test -p tcl-fuzz --bin tcl-fuzz signal_is_not_an_ordinary_exit` FAILED
(test-first-fail.txt): SIGTERM-killed sh == `exit 1` (`Ran { errored: true }`).
Archived draft patches/2202 (base harness blob 7b05d43b == rust) applied cleanly; review found it
made `characterize::classify` call a crashing implementation `Incomplete`; added a fix and test
`signal_terminated_oracle_is_incomplete_and_implementation_diverges` (fails on draft alone).

Product surface `tcl-fuzz run --iterations 5 --seed 1000`:
- reference wrapper ref-904-crash.sh (exec C 9.0.4 on crash.tcl): before `matched 2 | status 3`
  (campaign-before.txt), after `reference crashes 5`, 0 findings, exit 0 (campaign-after.txt).
- subject wrapper subj-crash.sh (exec C 9.0.5 on crash.tcl): before `matched 2 | status 3`,
  after `status 5` with `<terminated by signal 11>` recorded (scampaign-*.txt).
Gates: `cargo test -p tcl-fuzz` 108 passed; `make rust-check` EXIT 0; `make prep-pr` EXIT 0.
PR #2798 (commit de2a3f76b6, branch claude/great-wozniak-qjg1pn-2202, base 79857da2).
