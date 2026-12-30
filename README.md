# Program sets for checking a branch

Generators and comparison scripts. No CI, no pull request. Every script judges a build against real Tcl: the program runs under the pinned tclsh, and so does its `tcl opt` or `tcl minify` output, or `tcl diag` is compared with what tclsh does.

## Layout, fixed at `/tmp/steward`

- `run/`: this branch's `run/`. Run each script from its own folder, with a folder `t/` in it.
- `bin/tclsh8.4` … `bin/tclsh9.1`: the pinned releases (8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0), and `bin` first in `PATH`.
- `bin/tcl-NAME`, `bin/lsp-NAME` (`tcl-lsp-server`), `bin/tclvm-NAME`, `bin/f5-NAME` (`f5-query`), `bin/run_script-NAME` (standalone runtime): one build each. Build from clean with `--profile ci`, with `make ensure-bigip-control-rs` after every checkout. An old copy of the pinned parser gives a wrong `f5-query`.
- `tcllib-src/`: Tcllib at `2a63bf212cc6423efb7a39958596ae2a2333c266` (github.com/tcltk/tcllib). `run/files-src` lists its 882 files.

`check.sh NAME BASE` runs the usual selection. `I/N` is a share of a large set.

## Rules

1. First show that a set can fail: run it on a build that is known to be wrong.
2. In a Tcllib comparison read both lists, ADDED and REMOVED, and look at the code for each line. A REMOVED line that was true is a regression, even if the total is better.
3. "raises" means that Tcl raises `no such variable`. LOST under raises is a regression against `rust` or v2.2.7. LOST under runs is good. NEW under runs is a new false warning.
4. Report the numbers of both builds, never only a verdict.

## Known results (macOS, 29 December 2026)

`42f` = 14b35aa9d0 (#3442), `bbe` = bbe237a204, `rs29` = 1d0d55276a, `06i` = 06c06cd75f, `06j` = 0d55e511b5, `02k` = 8be7dc193b, `rt5` = 12c4a3cd8f.

| Set | Result |
| --- | --- |
| Tcllib | `allw.py` now runs with `--enable W123`, because the editor shows W123 by default and `tcl diag` doesn't. The totals below are without it |
| Tcllib, total warnings | 42f 48,046 (06i the same), 02k 48,014 (33 W210 removed, all false; one moved from `math/constants.tcl` 111 to 110) |
| `w3582 p.py` | 200 programs, wrong none anywhere. 06i gives every spelling the same codes as `short`; 42f has W308 on `class.full` and `class.abs`. `*.local` has W308 rightly |
| `w3582 tok82.py` | 06i 12 lines "same"; before it 8 "DIFF" |
| `w3591 p.py` | 120 configurations: 06j 0 wrong, rs29 51. `stats` differs rightly |
| `wargs nsren.py 8.6` | 6,480 programs, 14 false E00x and 430 missed, known; nothing new against 42f |
| `wargs once.py 8.6` | 2,400 programs, 1,362 warned of 1,572; no difference between 42f, 06i and 02k |
| `wlsp refs.py` | 16 wrong on 06i and 06h, known; 40 on 42f |
| `wtop p.py 8.6` | 3,780 programs. 42f: 175 false, 970 silent. **02k loses 125 true ones against 42f** (`up0`, `ns`, `inq`, `nss`, `catup`, mostly at top level): that is the fault that 5a72e7c3d3 repairs. It must lose none and keep the 80 false ones away |
| `w2290 p.py 8.6` | 2,160 programs. 42f 448 silent, 5 false; 02k 340 silent, 5 false (108 more true ones: `inf`, `ulff`) |
| `wmay p.py 8.6` | 1,148 programs. 42f and 02k 180 warned while running, 120 silent |
| `w3544 rt.py` | 10,240 programs. 02k against 42f: new 0, 2,238 gone |
| `walias p.py` | 3,612 programs, 1,138 on 42f, 06i and 02k |
| `w3428 5/8` | 02k 0 wrong. `1/8` on rt5: 2 (`RN.ns`, `AS.cat`), `2/8` without #3419: 3 |
| `w3419 7/11` | 02k 16 wrong; `3/11` 19 on 42f and rt5, 88 on bbe. The families `sbv fv fv2 up dfor inaq lmv trh` are known |
| `w3414 6/9` | 0 wrong |
| `wmin 27/40` | 0 wrong. `13/40`: 0 on rt5, 3 (`sb`, `sc`) on bbe |
| `i3438 n.py 8.6` | 14 known (`rd.ap`, `rd.run`) |
| `i03 p.py 8.6` | 1,800 programs. 42f 360 wrong, v2.2.7 306, b29ddbe7d9 none |
| `w3571 p.py 8.6` | 320 programs, no change between bbe and rt5 |
| `wrt p.py 4/24` with rt5 | wrong in `tclvm` / standalone: 8.4 19/37, 8.5 11/38, 8.6 25/52, 9.0 23/56, 9.1 24/57. Other shares have no baseline: compare two builds. `T.te.ar` changes from run to run |
| `wflow p.py 8.6` | About 4,950 programs that change a procedure in branches, loops and helpers. For a change that only makes the walk faster, `diag` must be equal to the build before it: 0 differences. `SHARE=3/12` with 12c4a3cd8f: 413 programs, rewrites 0 wrong, 5 false (4 in `if {0}`, 1 for a name that really is gone), 21 silent where both runs raise; bbe237a204 6 and 27, 24 programs differ |
| `w3594 p.py 9.0` | 1,302 programs, 1,278 run: `format`, `minify`, and `format` twice. 12c4a3cd8f: 269, 136 and 85 wrong. With chunk 08's fixes there should be none |
| `w3594 sel.py 8.6` | Format Selection over 614 ranges in 9 files. 12c4a3cd8f: 244 wrong |
| `wtl p.py 8.6` | 97 programs that hand a variable name to a Tcllib command, through every optimiser and minifier level. 7b2d43f20e: `compact` and `aggr` 18 wrong, `iso` 24 (`cmdline`, `asn`), the rest 0. All must be 0 |
| `wnest p.py 8.6 NEW OLD` | 6,162 programs with scripts nested in other frames. "raises LOST" and "runs NEW" must be 0. 7b2d43f20e against d333f18dcb: 3 accepted, 0 |
| `wtt cmp.py VERSION FILES` | `tcl test --json` against the counts of plain tclsh |
| `wnsb p.py 8.6` | A script in brackets that runs in a namespace. `SHARE=2/9`, 349 programs: 14b35aa9d0's code 70 false (58 W123, 12 E002), bbe237a204 12 false (E002) |
| `w2544 p.py 3/7` with rt5 | 8.5 7 wrong, 8.6 8 wrong (families A, P, E, D) |

The standalone runtime is built apart: `cd runtime/rust && cargo build --release --example run_script`.
