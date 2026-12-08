# #2127 / C55 — `string repeat` count and bound (group 12)

Worktree `/home/user/wt/2127`, branch `claude/great-wozniak-qjg1pn-2127` off
rust `ad097fb368`. Oracles: pinned tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5,
9.1.0 (`make ensure-tcl-deps`), runner `diffrel.sh <tclvm> <script> <out>
<releases>` (stdout, stderr, exit per release; `LIMIT_KB` is `ulimit -v`
for both sides). Every run here used `LIMIT_KB=2097152` (2 GiB).

"before" = tclvm built from rust `79857da256` (main checkout, 21:05);
"after" = fresh `cargo build -p tcl-vm-cli --bin tclvm` in the worktree with
the fix (21:59).

## What C does (measured)

`Tcl_GetIntFromObj` per release, through `string repeat ab $n`
(`pin8.tcl`, `count-edges*.tcl`, `words*.tcl`; outputs in `before/` and
`after/`):

| count | 8.4.20 | 8.5.19 | 8.6.18 |
|---|---|---|---|
| `100000000000` | `…as non-long integer`, NONE | same, `ARITH IOVERFLOW {…non-long…}` | `integer value too large to represent`, ARITH IOVERFLOW |
| `99999999999999999999` | too large, ARITH IOVERFLOW | same | same |
| `4294967295` / `-4294967295` | `{}` / `ab` (wraps) | same | same |
| `18446744069414584321` | `ab` (unsigned long window) | `ab` | too large |
| `9223372036854775808` | non-long, NONE | non-long, ARITH | too large |
| `09` | `expected integer but got "09" (looks like invalid octal number)`, NONE | no note, TCL VALUE NUMBER | TCL VALUE INTEGER |
| `{a b}` | `"a b"` | `"a b"` | `"a b"` (9.x: `a list`) |
| 60-byte word | 50 bytes quoted | 50 bytes | whole word |
| held double `[expr {1.5}]` | NONE | whole, NONE | TCL VALUE INTEGER |
| `NaN` | expected integer | expected integer, NUMBER | **too large**, ARITH IOVERFLOW |

Source: 8.4 `SetIntOrWideFromAny`/`TclCheckBadOctal`, 8.5 `Tcl_GetIntFromObj`
→ `TclGetLongFromObj` → `TclParseNumber`, 8.6.18 `Tcl_GetIntFromObj`
(`TclGetNumberFromObj`, `TCL VALUE INTEGER`, non-LONG types too large).

Product (`StringReptCmd`): `count > INT_MAX/len` is 8.5 `result exceeds max
size for a Tcl value (2147483647 bytes)` (NONE), 8.6 the same with `TCL
MEMORY`; alloc failure is `string size overflow, out of memory allocating
%u bytes` of `len*count+1` (INT_MAX+1 prints 18446744071562067968).

8.4.20 (pinned build) has no working overflow check — the back-division of
a signed product is UB and compiled away:

```
$ for s in 'string repeat abcd 1073741824' 'string repeat ab 1073741824' 'string repeat ab 2147483647' 'string repeat abc 1000000000'; do printf 'set ::errorCode NONE\nputs [list [catch {%s} r] [string range $r 0 80] $::errorCode]\n' "$s" > t84.tcl; ( ulimit -v 2097152; ulimit -c 0; timeout 20 tclsh8.4 t84.tcl > t84.out 2> t84.err ); echo "[$s] exit=$? out=$(cat t84.out) err=$(cat t84.err)"; done
[string repeat abcd 1073741824] exit=139 (SIGSEGV)
[string repeat ab 1073741824]   exit=134 err=unable to alloc 2147483649 bytes
[string repeat ab 2147483647]   exit=134 err=unable to alloc 4294967295 bytes
[string repeat abc 1000000000]  exit=134 err=unable to alloc 3000000001 bytes
```

9.0.5/9.1.0: `max size for a Tcl value (9223372036854775807 bytes) exceeded`
carries `TCL MEMORY` (VM had none, `max9.tcl`). `TclStringRepeat`'s string
path has `/* TODO - overflow check */`: `string repeat abc
6148914691236517206` (product wraps to 2) panics on all of 9.0.4, 9.0.5,
9.1.0 (`Failed to reallocate 3221225473 elements`, exit 132), and the
before-VM aborted the process (`memory allocation of 2147483648 bytes
failed`, exit 134) even under a value-size budget — the charge was for the
wrapped 2 bytes (`wrap9.tcl`).

## Before (rust 79857da256)

`before/status.tsv`: every 8.4–8.6 count past ±UINT_MAX/INT_MAX read as a
wide and failed as `string size overflow: unable to alloc N bytes`; 8.6
malformed counts coded `TCL VALUE NUMBER`; `a list`; NaN; 8.5/8.6 product
messages wrong; `Op::STR_REPEAT` read a malformed count as 0 and used
`str::repeat` (capacity-overflow panic on the wrapped product).
`cmd_string.rs` pre-charged with the release-blind `as_int`.

## Fix

- `tcl_cmd_core::index::read_c_int(ops, value, release)` — the C `int`
  read before 9.0 (reuses `whole_number`/`int_32`/`magnitude` the index
  reader uses; `ValueOps::as_c_int` from 9.0), refusals as above.
  `tcl_syntax::list::quoted_head` split out of `describe_bad_value`.
- `tcl_cmd_core::string::repeat_in` — 8.x count via `read_c_int`, product
  bounded at `INT_MAX` with the release's words, allocator refusal worded
  per release (`unallocated_before_9`); 9.x `repeat` gains `TCL MEMORY` on
  max-size and refuses a wrapped non-negative product as max-size.
  `dispatch_canon_in` routes `repeat` there.
- VM: `cmd_string.rs` pre-charge removed (the core charges the same limit
  through `admit_value_bytes`), `Op::STR_REPEAT` runs `repeat_in`.

VM-chosen answers where C crashes: 8.4 product past INT_MAX →
`string size overflow, must be less than 2147483647` (the refusal the
compiled-away check was written to give); 8.4 allocator refusal → `unable
to alloc N bytes` (8.4's panic text, catchable); 9.x wrapped product → 9.x
max-size refusal.

## Test first

```
cargo test -p tcl-vm --no-fail-fast --test release_number_semantics_e2e --test opcode_c_parity -- string_repeat str_repeat
```

Before the fix (`test-first-fail.log`): `str_repeat_runs_string_repeat`
failed (`expected an error, got Ok`); the semantics binary was SIGKILLed —
the unfixed 8.x read built an 8.6 GB string for `4294967295` — so it was
re-run under `ulimit -v 4194304`: both
`string_repeat_reads_its_count_as_its_release_does` and
`string_repeat_refuses_the_products_tclsh_crashes_on` failed with the
before messages. After: all three pass (`test-green.log`).

## After (fresh worktree tclvm)

`after/status.tsv`: report, pin8, pin9, pinprod, words, words84,
count-edges84, max9 and bounds match C on 8.5, 8.6, 9.0, 9.1, and on 8.4
wherever C 8.4 completes. Remaining DIFF rows:

- 8.4 `count-edges`, `bounds`, `pinprod`: C aborts (exit 134); VM refuses
  (rows above).
- 8.4 `ecode`: `incr x 1.5` on unset x — #2333's row, not this issue.
- 8.5/8.6 `fold`: new finding — the registry constant fold of `string
  repeat` reads `010` as decimal (top-level `string repeat a 010` is 10
  characters; C 8 and VM inside a proc 8).

## The issue's own row, per release

`report.tcl` (`string repeat ab 100000000000`), under `LIMIT_KB=2097152`,
fresh tclvm (22:09 build) vs C, `named-releases/` for the two releases the
issue names:

| release | C and VM (same) |
|---|---|
| 8.4.20 | `integer value too large to represent as non-long integer`, NONE |
| 8.5.19 | the same, `ARITH IOVERFLOW {integer value too large to represent as non-long integer}` |
| 8.6.18 | `integer value too large to represent`, `ARITH IOVERFLOW {…}` |
| 9.0.4, 9.0.5, 9.1b0, 9.1.0 | `string size overflow: unable to alloc 200000000000 bytes`, `TCL MEMORY` |

The issue gives 8.6's message for 8.4 and 8.5 as well; measured, those two
say `as non-long integer`.

## Delivery

Commit 7e6d4e5a1d on claude/great-wozniak-qjg1pn-2127 (off rust ad097fb368),
PR https://github.com/bitwisecook/tcl-lsp/pull/2813. Final gates on that tree:

```
cargo test -p tcl-vm --test release_number_semantics_e2e --test opcode_c_parity   # 89 + 16 passed
make rust-check   # exit 0 (first attempt failed on a stale tcl-syntax check artifact
                  #  reused from a target dir moved in from another worktree; touching
                  #  the changed files forced the rebuild; see P67 note on moved targets)
make prep-pr      # exit 0
```
