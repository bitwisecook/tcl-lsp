# Optimisation Profiles

This directory demonstrates the five optimisation profiles and the output each
produces from a single input file.

## Files

| File | Description |
|------|-------------|
| `input.tcl` | Source file exercising the optimisation passes (O100-O130) |
| `profile_readability.tcl` | Output at **readability** — idiomatic rewrites only |
| `profile_standard.tcl` | Output at **standard** — readability + constant folding |
| `profile_full.tcl` | Output at **full** — all passes, single pass |
| `profile_aggressive.tcl` | Output at **aggressive** — all passes, multi-pass to fixpoint |
| `deep_pipeline.tcl` | Deep multi-pass stress sample — layered so each optimisation exposes the next (5+ passes, interprocedural folding). Runs on C Tcl 9; the optimised / formatted / minified forms all print the same line (see its header comment). |

## Profiles

### `off`

All optimisations disabled. Output is identical to `input.tcl`.

### `readability` (editor default)

**Enabled codes:** O111, O114, O115, O117, O120, O128 (6 codes)

Idiomatic Tcl rewrites only — no code removal or restructuring:

- `set x [expr {$x + N}]` &rarr; `incr x N` (O114) — the target must provably
  hold an integer, since `expr` promotes a float operand where `incr` errors
- `[string length $s] == 0` &rarr; `$s eq ""` (O117)
- `==`/`!=` on strings &rarr; `eq`/`ne` (O120)
- Redundant nested `[expr {...}]` removed (O115) — in a branch condition **and**
  in a `return` body
- Unbraced `expr` bodies flagged (O111, paired with W100)
- `end`-relative index rewrites (O128)

These suggestions improve clarity without changing the structure of the code.
They never delete lines or introduce new variables. **4 rewrites** on the
sample input.

### `standard`

**Enabled codes:** readability + O100-O105, O110, O113, O116, O118, O119, O129,
O130 (19 codes)

Adds constant folding and pattern recognition on top of readability:

- String build chains folded into a single `set` (O104)
- Constants propagated into expressions and commands, and those folded
  (O100-O103, O116, O118): `set half 15`, `set threshold 40`,
  `set colours {red green blue}`, `set second beta`
- `set route [passthrough 42]` becomes `set route 42` (O103)
- Expression canonicalisation (O110): `$request_count + 1 + 2` becomes
  `$request_count + 3`, because `llength` gives an integer. Over a double the
  regrouping changes the answer — `set x 10000000000000000.0; expr {$x + 1 +
  2}` prints `10000000000000002.0` under tclsh 8.5 to 9.1, `expr {$x + 3}`
  prints `10000000000000004.0` — so a value of unknown type keeps its order

Shows "this could be simpler" without deleting any code. Dead stores from
constant propagation remain in the output — the code is simplified but not
shortened. **18 rewrites** on the sample input.

`return [expr {$r ** 2}]` in `square` is left as written: nothing proves that
its parameter is a number. With `set r [llength $l]` before it, the same
expression becomes `$r * $r`.

### `full`

**Enabled codes:** all 31 codes, single pass

Adds dead-code elimination, code motion, and recursion transforms:

- Dead stores removed (`set stale 1` before `set stale 2`)
- Unreachable `if {0} { ... }` blocks removed
- Unused variable assignments removed
- Loop-invariant code hoisted
- Single-use variables inlined

This profile changes the shape and length of the code. **24 rewrites** on the
sample input.

The `factorial` stanza is left as written. A `while {1}` loop (O122) or a
`tailcall` (O121) would run where the recursion stops at the interpreter's
recursion limit, so both need a proof that the depth does not matter, and none
is available yet.

### `aggressive`

**Enabled codes:** all 31 codes, multi-pass (up to 5 iterations)

Same passes as `full`, but after applying rewrites, the source is recompiled
and re-analysed to find opportunities exposed by earlier passes. In
`build_banner`:

1. Pass 1: the three string steps become `set msg {Hello World}`
2. Pass 2: `return $msg` becomes `return {Hello World}`
3. Pass 2: the now-unused `set msg` is removed

The aggressive profile finds **26 rewrites** on the sample input. Convergence
is typically 3-4 iterations even for large codebases; the multi-pass engine
stops early when the source text reaches a fixpoint (no further changes).

Every output prints exactly what `input.tcl` prints under tclsh 8.6 and 9.0.

## Defaults per surface

| Surface | Default Profile | Rationale |
|---------|----------------|-----------|
| Editor diagnostics (squiggles) | `readability` | Non-intrusive while editing |
| `/optimise` chat command | `full` | Explicit user action |
| CLI `optimize` | `full` | Explicit user action |
| MCP `optimize` tool | `full` | AI-driven, explicit |
| AI skills | `full` | Explicit |

## O115 and trust in `expr`

O115, like O101 and O129, needs proof that `expr` is untouched across the whole
file: a command the analysis cannot resolve could `rename` it. Measured under
`readability`, on `proc double_expr {x} { return [expr {[expr {$x * 2}]}] }`:

| file | O115 |
| --- | --- |
| `double_expr` alone | fires |
| `double_expr` + the `factorial` stanza | fires |
| `double_expr` + `proc g {cmd} { $cmd }` | **not reported** |
| `double_expr` + `rename ::expr e` in a proc body | **not reported** |
| `double_expr` + `proc ::expr` defined in a proc body | **not reported** |

A file that stops with an error before its end gets few rewrites: the commands
after the error never run, so nothing about them can be proved. The sample sets
`request_count` for that reason.

## Design decisions

1. **O111 is in readability** — bracing expressions is an idiomatic Tcl best
   practice and pairs with the W100 diagnostic warning.

2. **Editor default is `readability`** — 6 non-intrusive hints with no code
   deletion. Users who want more can change to `standard` or `full` in settings.

3. **`aggressive` is a separate profile**, not a `--multi-pass` flag — one
   dropdown, and no multi-pass readability (which would be pointless).

4. **Profiles resolve to `disabled_optimisations` sets**, so every consumer
   keeps using per-code filtering. A profile is a configuration-layer concept.

5. **Individual O1xx toggles override profiles** — three-state logic
   (`null`/`true`/`false`). `null` means "inherit from profile".

## Regenerating samples

```bash
for p in readability standard full aggressive; do
    tcl opt --profile "$p" samples/optimiser/input.tcl \
        > "samples/optimiser/profile_$p.tcl"
done
```

The committed outputs are exactly what that loop produces;
`samples_optimiser_profiles_are_regenerated` in `rust/tcl-cli/tests/cli.rs`
fails if they drift.
