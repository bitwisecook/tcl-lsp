# Chunk 11: programs, scripts and results at the stop of 2026-12-24

The scripts name their old scratch folder in `S=`; set it to this one. They want the binary under test in `$S/bin/NAME` and the pinned shells as `$S/pin/tclsh8.4` to `tclsh9.1`. Each runs a program before and after `tcl opt --profile full` and compares the output.

| File | For | Use |
|---|---|---|
| `ei.py` | #3355, PR #3424 | `ei.py BIN 8.4,8.5,8.6,9.0,9.1`: 20 programs. The replay after the merge |
| `xp/run.py`, `kt/` with `esc.sh`, `one.sh` | #3296, #3338, #3345, PR #3434 | 2,464 programs; 48 with escaped text |
| `nf/run.sh` | #3347, #3297 | `nf/run.sh BIN "8.6 9.0"`: 18 programs |
| `nx/gen.py` | #3347 | `gen.py BIN 8.6 SHOW`: 4,800 programs |
| `nx/deep.py` | #3347 | the same code inside a called procedure; **no result yet**, two runs were cut off |
| `u0/gen.py` | #3436 | `gen.py BIN 8.6`: 1,372 programs |
| `xp/tl.py` | cost | rewrites on tcllib 2.0, two binaries |
| `suite.py`, `g.sh` | gates | suites one binary at a time; all gates of a worktree |
| `four.sh`, `five.sh` | gates | the shorter gates of #3424; the gates #3347 still needs |

`nx/gen.py` and `u0/gen.py` first read the variable with `[catch {set n}]`, which hides a stale forward. Results from before 2026-12-24T07:50Z with them prove less than they say; both read it directly now.

## Results

- #3424 `8ad16e595`: `gates-3424-8ad16e595.txt`, all pass.
- #3434 `afa0bf533`: `gates-3434-afa0bf533.txt`, all pass.
- #3347 `f26cd30d9`: `gates-3347-f26cd30d9.txt`: one regression, `w210_checks_the_read_at_its_place_in_substitution_order_2954`; clippy, `rust-check` and `prep-pr` pass. `u0/gen.py` 0 wrong on 8.4, 8.5 and 8.6 (282 on `rust` `87e5bca46`, 8.6). `nx/gen.py`, direct read: 0 wrong on 8.6 with `a1b58e088`.
- #3347 `58a6db5a3` (the fix): `value_transfers_cli_diag` 79 pass, `other_frame_code_cli_opt` 5 pass. Full gates **not** run.
- Known failures: `a_spawned_tcl_keeps_its_pack_cache_out_of_the_user_cache` fails only under `suite.py`; `an_operand_that_is_nan_keeps_its_error` is corrected on `rust` since #3410.
