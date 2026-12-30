# Runtime performance: #2948, #2949, #2951, #2973, #2974, #2978, #2980, #2983

Chunk 16, 24 December 2026. The fixes are merged in #3643; the numbers on merged `rust` (e7bc2978d0) are in a comment on each issue. The base is `rust` `efd65ec11`.

## Method

Release builds of both runtimes, base and branch. [`bench.py`](scripts/bench.py) alternates the builds, pins each child to one CPU, and reports the median child CPU time with its range. Output is the same in every pair. [`diff.sh`](scripts/diff.sh) compares both runtimes with C Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The machine is a shared four-CPU cloud VM (Xeon, 2.30 GHz), so small differences mean little. An empty `tclvm` script takes about 100 to 130 ms on it.

## Results

Milliseconds, process start included.

| Issue | Case | VM before | VM after | Standalone before | Standalone after |
| --- | --- | ---: | ---: | ---: | ---: |
| #2948 | 150 `string index`, 1,000,000 characters | 1,381 | 142 | 2,339 | 102 |
| #2948 | the same, `end` of 1,000,000 `é` | 1,354 | 193 | 2,835 | 640 |
| #2948 | read each of 10,000 characters | 715 | 240 | 1,678 | 206 |
| #2951 | source 10,000 commands | | | 452 | 66 |
| #2951 | source 40,000 commands | | | 7,164 | 127 |
| #2973 | `regexp -all`, 48,000 matches | 1,164 | 152 | 1,097 | 71 |
| #2973 | `regsub -all`, 48,000 matches | 1,215 | 169 | 1,103 | 93 |
| #2973 | 20,000 short `regexp` calls | 1,107 | 956 | 621 | 517 |
| #2974 | 100 `package require`, 1,600 versions | 357 | 269 | 212 | 160 |
| #2974 | 100 `package require`, 6,400 versions | | | 768 | 542 |
| #2978 | load 200 SCF pool and virtual pairs | about 16,000 | about 1,000 | about 37,600 | about 3,500 |
| #2978 | empty script (start-up) | 130 | 105 | | |
| #2980 | namespace 400 levels deep | 248 | 165 | | |

- **#2949** needs no change. #3096 had already made the search linear. Ten misses with a repeated prefix in 200,000 characters cost under 10 ms above start-up; C Tcl 9.0.5 needs 8.9 s.
- **#2983** needs no change. `check_simple_arity` is 1.3% of all instructions (callgrind, inclusive) for a file of 60 `puts` commands with 4,000-character escaped words.
- **#2974 / P49:** packages are already indexed by name. 3,000 unrelated registrations take the whole run from 102 to 132 ms, the registrations included.
- **#2980:** wide namespace trees (8,000 siblings) do not change.

## What is left

- **#2978:** the loader's cost was the quadratic `string index`, not its compilation. Loading is now linear in the input (50 to 400 pairs). C Tcl takes about 20 to 35 ms, so general interpretation remains slower: about 11 µs in the VM and 25 µs in the standalone runtime for each pass of a four-command character loop. Compiling `scf_loader.tcl` takes the VM about 200 to 300 ms.
- **#2948:** the standalone runtime still copies the value once or twice for each read, and both runtimes scan it to count characters. This is about 0.3 to 0.6 ms for each read of 1,000,000 characters. C Tcl caches the count in the object.

## Correctness

- Five differential scripts on five releases: unchanged on 9.0 and 9.1. On 8.4 to 8.6, `diff2` goes from 180 differing lines to 24. The 156 are #3500, fixed on this branch: every release but 9.0.5 starts a new subject where a search resumes, so `regexp -all {\Aa} aaa` is 3. The 24 are the wording of one error message, #3502.
- New vectors `string_unit_reads` and `regexp_subject_start` run on both runtimes against each release's recorded output.

Raw output is in [`raw/`](raw/): `*90.txt`, `*mix*.txt` and `*re2.txt` for the benchmark, `scf-final.txt` for the SCF loader, `diff-*.txt` for the differential, `final-vm.txt` for the last build.
