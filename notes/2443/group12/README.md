# #2443 / #2444 — group 12 replay

Both issues were closed by #2464 (merge f7aaeb4b14). GitHub's compare of
f7aaeb4b14...14ab98ca7d reports ahead=489 behind=0, so the merge is an
ancestor of rust 14ab98ca7d.

## Harness

The harness runs the issues' exact bodies through the public `Engine` API on
both engines. The files in this directory are `replay_cases.rs` plus one test
per engine.

- Budget: 1000 commands, a 5 s wall clock and `max_value_bytes` 64.
- A host command `exhausted` returns `BudgetExceeded(Commands)`.
- The controls stay below the cap.
- The last row runs a caught breach, then a fresh invocation on the same
  engine.

Each test was copied into the engine's tests/ for the run and removed after.
The tree was clean rust 14ab98ca7d with a per-worktree target and
LANG=C.UTF-8.

```
cd rust && cargo test -p tcl-engine-tclvm --test replay_2443_2444 -- --nocapture
cd runtime/rust && cargo test --locked --features engine --test replay_2443_2444 -- --nocapture
```

## Result

Both engines gave the same result on every row, and both tests passed:
`test result: ok. 1 passed`.

| tag | body | result |
| --- | --- | --- |
| #2443 host | `catch {exhausted}; return exact` | Err(BudgetExceeded(Commands)) |
| #2443 value | `catch {string repeat abcdefgh 100}; return exact` | Err(BudgetExceeded(ValueSize)) |
| #2443 control | `catch {string repeat abcdefgh 8}; return exact` | Ok("exact") |
| #2443 control | `catch {error boom}; return exact` | Ok("exact") |
| #2444 cat | `return [string cat abcdefgh ×9]` (72 bytes) | Err(BudgetExceeded(ValueSize)) |
| #2444 lrepeat | `return [lrepeat 100 abcdefgh]` | Err(BudgetExceeded(ValueSize)) |
| #2444 control | `string length [string cat abcdefgh ×8]` | Ok("64") |
| #2444 control | `string length [lrepeat 7 abcdefgh]` | Ok("62") |
| #2444 control | `return [string cat ab cd]` | Ok("abcd") |
| #2443 next | caught breach, then `return exact` on the same engine | Err(Commands) then Ok("exact") |

The engine-budget runtime replay that the earlier notes left pending is now
done. No product change is needed.
