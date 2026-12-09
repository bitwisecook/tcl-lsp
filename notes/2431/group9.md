# #2431, #2373, #2234 — group 9 (2026-12-09)

Base `origin/rust` c15ee09e0a; worktree `/home/user/wt-2431`, branch `claude/group9-2431`.
#2373 and #2234 are the same cause seen from the auto-detected fallback and from the
argument-propagation route, so one branch fixes all three.

## Witnesses (tclsh 8.4.20 / 8.5.19 / 8.6.18 / 9.0.5 / 9.1.0, stdin)

| Source | 8.4 | 8.5 | 8.6 | 9.0 | 9.1 |
|---|---|---|---|---|---|
| `puts [expr {0o17 + 1_000}]` | syntax error | invalid bareword | invalid bareword | 1015 | 1015 |
| `puts [expr {2**3}]` | syntax error | 8 | 8 | 8 | 8 |
| `puts [expr {"a" in {a b}}]` | syntax error | 1 | 1 | 1 | 1 |
| `puts [expr {"a" lt "b"}]` | syntax error | invalid bareword | invalid bareword | 1 | 1 |
| `puts [string cat a b]` | bad option | unknown subcommand | ab | ab | ab |
| `puts [string reverse abc]` | bad option | cba | cba | cba | cba |
| `puts [dict create a 1]` | invalid command | a 1 | a 1 | a 1 | a 1 |
| `puts [lrepeat 2 x]` | invalid command | x x | x x | x x | x x |
| `puts [lreverse {a b}]` | invalid command | b a | b a | b a | b a |
| `puts [string length "\x41424344"]` | 1 | 1 | 7 | 7 | 7 |
| `puts [expr {0.1 + 0.2}]` | 0.3 | 0.30000000000000004 | same | same | same |
| `proc p {} {return [expr {10000000000000002.0}]}; puts [p]` | 1e+16 | 10000000000000002.0 | same | same | same |
| `proc q {x} { if {$x == "1_000"} … }; q 1000` | no | no | no | `<1000>` | `<1000>` |

Before: `tcl opt --profile full --dialect tcl` folded each to one release's answer, and with no
dialect `tcl opt` used tcl8.6 (`q` folded its arm's read to `<1_000>`).

## Fix

- `DialectProfile::release_ladder` (tcl-dialect): the five release profiles a release-less Tcl
  surface (`tcl`, `tk`) stands for.
- `tcl_expr_eval`: both engines evaluate under each release's `FoldPolicy` and decline
  (`ReleaseAmbiguous(NumeralGrammar)`) unless answers and resulting `EvaluationState` agree.
  Each release starts from one snapshot; nested scripts run once and are replayed
  (`ExprServices::nested_answer`) so writes and route tallies are not repeated. `eval_under`
  reads numerals by `numbers_or_inferred` (8.4 has no `0o`/`0b`: tclsh 8.4.20
  `syntax error in expression "0o17 + 1"`, 8.5.19 onwards `16`).
- `const_subst`: a command/subcommand folds only where every release's surface admits it; a
  word whose escapes two releases decode apart (`escapes_read_apart`) is not constant.
- `value_transfer`: the same escape check in the lattice and call arguments.
- `propagation` O129: abstains where any release reads the folded spelling apart.
- CLI: `tcl opt` and `tcl minify` fall back to `tcl`, not `tcl8.6`
  (`InputDocument::rewrite_dialect`, `combined_rewrite_dialect`).

## Tests

- `value_transfers_cli::a_release_less_rewrite_keeps_what_the_releases_answer_apart` (tcl-cli):
  every row above under `--dialect tcl` and no dialect; `q` keeps `== "1_000"`, and `q`'s
  `opt` rewrite, its `minify --aggressive` output and two folded controls print the same as the
  source on every tclsh from 8.4. Watched failing first: product stashed, first witness
  `puts 1015`. The minify leg was watched failing with only the minify fallback reverted:
  `tclsh9.0 None: left Some((true, "<1000>\n")) right Some((true, "no\n"))`.
- Unit: `a_release_less_profile_folds_only_what_every_release_agrees_on` (tcl_expr_eval),
  `a_release_less_registry_folds_only_what_every_release_has` (const_subst),
  `only_a_release_less_tcl_surface_folds_across_the_release_ladder` (profile).

Existing tcl-cli tests that folded with no dialect (all failed after the fallback change):
- `cli_publishes_project_pack_hooks`: the fixture pack declares `dialects tcl8.6+`; now `--dialect tcl8.6`.
- `the_completion_test_reaches_every_surface`: tenant body uses `string cat`; `opt` names
  tcl8.6, and with no dialect the forwarded value is kept.
- `opt_folds_the_wide_edges_only_where_the_release_computes_them` and
  `opt_folds_string_is_double_range_errors_per_release`: `None` now declines. Measured:
  `string is double` of `1e400`/`-1e-400`/`-strict 1e400`/`4.9e-324` is `0 0 0 0` on 8.4.20 and
  `1 1 1 1` from 8.5.19; `expr {-(-9223372036854775808)}` is `-8` on 8.4.20 and
  `9223372036854775808` from 8.5.19.
- `samples_optimiser_profiles_are_regenerated`: with no release O119 packed into
  `foreach {a b c} {1 2 3} {break}` and O122 declined (`lassign` is 8.5+). `input.tcl` now carries
  `# tcl-dialect: tcl8.6`; regenerated outputs differ only by that line. (A
  `package require Tcl 8.6-` line instead switched the expr-trust gate off and lost many folds.)

## Suites (per-worktree target, LANG/LC_ALL=C.UTF-8, TCL_LSP_TCL_ROOT* pinned)

`cargo test --no-fail-fast -p <crate>`, one at a time:
- tcl-dialect 208 passed
- tcl-cli-support 32 passed
- tcl-compiler 10530 passed, 6 ignored
- tcl-cli 354 passed
- tcl-lsp-core 3712 passed
- tcl-vm 1752 passed

## Not changed

The MCP `optimize` tool and the LSP read the session or configured dialect, whose default is a
setting rather than a fallback; left as they are.

## Performance (separate from correctness)

Under a release-less profile each expression is evaluated once per release (up to five times),
from a cloned `EvaluationState`; nested scripts run once per distinct (script, state) and are
replayed. Named-release profiles take the single-release path unchanged. Not benchmarked.
