# Optimisation passes

The Rust optimiser consumes the retained `CompilationUnit` facts after CFG,
SSA, SCCP, type, effect, and interprocedural analysis. Its implementation is
under `rust/tcl-optimiser/src/`, with GVN in `src/gvn.rs`.

## Pass ownership

- `manager.rs` orchestrates the pass sequence and groups findings.
- `propagation.rs` performs constant, copy, load, and command-substitution
  propagation, including O100–O103 and related literal folds. O100's use-site and use-in-return forwards, O103's return
  fold and O127's skip each check `SccpResult::materialises` first: a
  value a route constructed rather than read from the source (`binary
  format`'s byte array) is never spelled into the rewritten program, so
  the optimised source keeps the command that built it. A name a
  statement's own `[…]` substitutions write holds, after the statement, what
  the last write left there, so O100 forwards it: over `x` = 1,
  `set r [expr {$x + [incr x] + $x}]; puts $r; puts $x` becomes
  `puts 5` and `puts 2`. O102 forwards a literal load past no such write: a
  statement's reads beside a write its own substitutions make are read by
  name, so no word of that statement is an operand to forward. O103's
  argument-independent path reads a procedure's summary, whose constant
  return is the value its own lattice, run with no call-site seed, proves at
  every exit, so a computed return folds as a literal one does,
  spelled exactly as the procedure returns it. A call to a procedure of the
  module is applied as its transfer summary says: a place a
  `Name` argument names holds what a re-run of the callee, seeded from the
  caller's places, leaves in it, so after `set n 1; bump n` O100 forwards
  `n` as 2, `[p]` folds on the argument-independent path where `p`'s only
  write is through `bump` to its own `n`, and the argument-sensitive path
  re-runs `bump` seeded from the caller's `n` (`[q 5]` is 6) and runs the
  procedure calls a return's expression makes (`[rec 4]` is 10). One
  summary serves every caller, so `bump n; bump other` leaves `bump`'s body
  as written; a constant argument is propagated into a callee's body only
  where every call site — a command substitution nested in a word among
  them (#2134) — passes it. A body no call in the file reaches is read in the
  command table the loaded file leaves, so it is rewritten only when each
  top-level command is known to finish or raise and to replace no command.
  `pwd`, `open`, `variable` and `package require Tcl` do; `eval`, `source`,
  `trace add` and `lsort -command` do not. A known variable inside an
  expression whose result is unknown is written as its value, a loop that
  never runs keeps the values before it, and a read of a namespace variable
  the file never sets may succeed or raise.
- `expr_simplify.rs`, `branch_folding.rs`, and `pattern_recognition.rs`
  implement expression and structural rewrites.
- `elimination.rs` owns dead-code, dead-store, and scope-aware elimination;
  optimiser-authoritative O109 findings also feed Explorer dead-store views.
  A store is removable only when no value read and no existence read of its
  version remains (`[info exists x]`, `[array exists x]` and an unbind all
  count, and so does a read inside a braced `expr`, and a read beside a write
  the same statement's substitutions make: in `puts [expr {$x + [set x 10] +
  $x}]` the first `$x` runs before the nested `set`, so the store ahead of the
  statement still feeds it), and an unbind statement is never removed. A
  store whose value can raise stays too (#2249): a read of a variable the
  existence rung does not hold `Bound(Scalar)` where the statement reads it,
  an element read, an `expr` or a command substitution that does not fold
  cleanly — a definition a raise preserved is no clean fold, and a call to a
  procedure, however pure, is not one either, unless the interprocedural
  summary proves the procedure pure and completing whatever its arguments
  hold (`ProcSummary::completes`: a straight-line body that reads only what
  it set and runs only commands that complete so, without recursion or a
  word the release's parser rejects) and the
  call resolves to it from the caller's namespace with a word count its
  parameters accept, its `proc` statement surely run before the call — a
  statement the
  solver proves raises where a handler is thrown to (`SccpResult::raised`),
  whose effect is the raise, and an `incr` unless its
  amount is a literal integer, its place holds an integer wherever it is
  bound, and the place is bound where the statement reads it or every
  release the target profile spans creates an absent cell (8.5 onwards).
  O107 removes the blocks applied
  reachability drops: a flattened `switch`'s dead arm, whose blocks the
  dispatch chain gives it, and never an opaque form's, whose arms have no
  blocks (I231 reports both). It leaves a statement of a dead block whose span
  holds code that runs: the binding of a `try` handler's variables carries the
  span of the whole `try`, so a handler that never runs loses its script and
  the `try` stays ([cfg-construction.md](cfg-construction.md) § *Exception
  edges*).
  `structure_elimination.rs` removes the compound statements the solver's
  facts decide (O112): an `if`, `while` or `for` condition on the shared
  expression route over the propagated environment, and a `switch` from the
  decision the solver made for it — the selection record at the statement
  for an opaque form (`-glob`, `-regexp`, `-nocase`, a fall-through arm,
  `case`), the applied branches of the dispatch chain for a flattened one
  ([sccp-core-analyses.md](sccp-core-analyses.md) § *Selection records*). It
  folds a `switch` only where every member of the subject runs one body, and
  leaves alone one the solver never analysed — a statement inside an opaque
  `catch` body has neither a record nor a chain. `method_barrier.rs` decides
  which TclOO methods propagation must leave alone.
- `propagation/increment_dispatch.rs` keeps a constant out of an `incr` word
  when the literal could select the compiled immediate, which wraps at the edge
  of a wide where the amount read from the stack widens (#3222).
- `code_sinking.rs` moves an assignment into the one branch that reads it. The
  move is made only when every read follows the new position, nothing between
  the two writes what the value reads or sees the target, no command it runs is
  rebound, and neither the value nor the store can raise.
- `tail_call.rs`, `unused_procs.rs`, `chain_fold.rs`, and
  `end_offset.rs` implement their named specialised rewrites.
- `gvn.rs` handles value-numbering and CSE candidates. A Tcl command call is
  only eligible when registry purity, result stability, completion, mutable
  world state, dispatch dependencies, and trace policy are all proven.

## Rewrite extents

`helpers/spans.rs` owns the statement-level span arithmetic every pass shares,
and is the only place that arithmetic lives.

An IR statement span follows the lexer's inner-end convention: a statement
whose last word is quoted, braced, or bracketed stops *on* that word's closer.
That is correct for the analyser's `cmd.range` consumers and wrong for an
emitted rewrite, so a pass that replays or removes a statement widens the span
through `full_rewrite_span` first. Text replayed from an unwidened span carries
an opener without its closer, and a removal leaves the closer behind.

Two extensions then decide how much surrounding whitespace a removal takes:

- `line_delete_span` takes the statement's own indentation and its trailing
  newline, for a caller that knows the statement owns its line.
- `statement_delete_rewrite_range` takes the whitespace and one separator
  between two statements, bounded by where the next one starts, for a caller
  that tracks a successor.

A removal's extent is not free to grow. Rewrites that overlap are arbitrated
against each other and the loser is dropped, whole group at a time, so widening
one pass's removal can silently cost another pass its rewrite: extending the
dead-store removal to the following statement's start is enough to take the
O119 `lassign` packing with it. Change an extent only with the sample outputs
under `samples/optimiser/` regenerated and read.

The stable O-code catalogue and priorities are registry/compiler data consumed
by these modules. Add a pass beside its Rust owner, add focused tests, and
surface any durable result through the generic Explorer contract.

## Catalogue and implementation ownership

`tcl-core-types::DiagCode` owns each O-code's stable spelling, category,
description, and optimisation-profile membership. `cargo xtask diag-tables`
projects that metadata into
[`docs/generated/optimisation_codes.md`](../../generated/optimisation_codes.md),
and its check mode plus unit test reject drift.

`optimiser::PassId` owns selectable pass ordering. The modules above own the
implementations and may share an O-code when they report the same user-visible
rewrite from different IR shapes. Consequently there is deliberately no second
hand-maintained one-code-to-one-module catalogue. Per-code KCS pages own the
user explanation; this design document owns pass-level architecture.

Backend semantic AOT transforms are a different control surface. They remain
independently disableable and off by default under
[`semantic-aot-optimisation.md`](semantic-aot-optimisation.md), and do not
receive O-codes unless they also produce a source-level optimisation finding.
The implemented guarded `string length` and sealed native-i64-add selections
therefore appear as typed code-generation/region-plan evidence, not as a new
O-code or as an implicit member of `readability`, `standard`, `full`, or
`aggressive`.

## Reuse by semantic AOT

The generated catalogue is the authority for the meanings and profile
membership of O100–O130. The groups below describe shared proof inputs; they
are not a second code-to-module catalogue. In particular, `PassId` covers the
nine selectable source-rewrite passes, while GVN, compiler checks, and the
paired O111 hint also have production sites outside that enum.

| Catalogue entries | Shared input relevant to semantic AOT | Current relationship |
|---|---|---|
| O100–O103 | SSA values and uses, SCCP constants (a command's value through its registry-declared route, under the module's command trust; `expr`'s own route is the shared engine's full value, so a string or boolean result folds beside a numeric one, and O101 and the return and call-site folds re-ask that route under the rewrite's whole-module trust rather than a private folder; a statement whose `[…]` substitutions write is evaluated once with its word effects, the definition point paired with it, so the names it writes are proved the value the last write left; a bounded loop the solver runs to its exit states what it leaves, which decides a branch after the loop and lets the argument-sensitive O103 re-run fold a callee that counts in a loop), type facts, command binding, variable observability, and interprocedural call facts (O103's argument-independent fold reads the procedure's seedless lattice, and answers only a call its re-run could make: every word after the head literal, and a count the parameters accept; the re-run reads no exit past a statement the flow graph keeps whole that may run a `return` of its own; a call to a procedure of the module applies its transfer summary, a place its `Name` argument names holding what a re-run of the callee seeded from the caller's places leaves; both readings take a statement the run proves raises, and a call that cannot complete under its seeds, as the end of a path, and read no value where the run holds one or a call whose completion no re-run decided) | Material inputs to the common direct-call, slot, and native-integer proofs. AOT consumes the retained analyses, never the emitted rewrite or its O-code. |
| O105–O106 | Registry-derived invocation legality, effects, mutable-world barriers, dominance, and loop structure | The invocation-legality primitives also serve executable semantic analysis. The common AOT selector does not consume GVN, PRE, CSE, or LICM candidates. |
| O107–O109, O112, and O126 | SCCP reachability, SSA def-use (a nested cell update's read and a read inside a braced `expr` are uses of the stores they read, a statement's reads beside a write its own substitutions make are by name, an existence read — `[info exists x]`, `[array exists x]`, an unbind — is an SSA use of the version it observes, a call observes the names its callee's global-write summary holds, a write inside a `catch` or `try` body that a substitution runs also reads the version before it, which the body may leave in place, and a φ's read over the edge from the block before a `catch` or `try` body counts only where the solver opens that edge, which it leaves closed where the body's first command certainly raises after a store), place/alias facts, and effect tests (a store or condition whose value is unknown goes only when its substitutions are proven pure and cannot raise; a condition whose value is decided goes when each of its commands states no write); O112 decides a condition on the shared expression route under the rewrite's whole-module trust, so it never decides past the target's tower or over a math function the module rebinds, and a `switch` only from the solver's selection, so an arm the solver did not select is never folded | Inputs overlap with conservative AOT reasoning, but DCE, dead-store, and structure-elimination results are not AOT evidence. Current AOT does not use an O107 reachability decision to erase a region or an O109 result to erase storage. |
| O110, O113, and O114 | Tcl expression parsing, type facts, and integer semantics | Native-integer proof reuses the common expression/type/range substrate. It does not consume expression rewrites or the `incr` suggestion. O110's additive/multiplicative regrouping (`reassociate_node`) requires every variable term to be a proven-integer type; a closed subtree still folds regardless, but an unproven float term (`set x 10000000000000000.0; expr {$x + 1 + 2}`) is left alone rather than regrouped, because floating-point addition is not associative (`value-transfers-migration.md`'s O110 row and its Partial-knowledge row). |
| O116, O118, and O129 | Registry const-fold identities, result stability, command-binding trust, traces, and shared Tcl primitives | Guarded intrinsic planning overlaps with those registry and dispatch facts. A compile-time folded value or O129 finding cannot authorise live intrinsic dispatch. |
| O104, O111, O115, O117, O119, O120, O128, and O130 | Primarily source-form, readability, or local pattern evidence; O104/O130 classify a chain by the registry's resolved cell update, fold a `$var` piece through the lattice, and consult variable observability before folding writes | No material result currently feeds semantic AOT. A later selector may reuse a common parser or primitive, but must construct its own typed proof. |
| O121–O125 and O127 | Call graph, CFG, def-use, purity, and use-placement facts | Some inputs are common, but tail-call, recursion, unused-procedure, sinking, and single-use-inline findings do not select AOT regions or frame plans. |

The current fact boundary is:

| Fact owner | Source-optimiser use | Semantic-AOT use |
|---|---|---|
| `CompilationUnit` / `FunctionUnit` SSA and def-use | Propagation, elimination, GVN, and data-flow diagnostics | Exact caller values, result identities, and materialisable-slot candidates |
| SCCP value lattice | Constant propagation, branch folding, and elimination | Constants and interval seeds; the source rewrite is irrelevant |
| Type lattice and `intervals` | Expression and idiom legality | Actual-argument types and non-wrapping integer ranges |
| `command_binding`, registry invocation facts, and module trace/mutation summaries | Builtin folding, propagation, GVN legality, and trace-sensitive rewrites | Direct-procedure identity, internal operation identity, dispatch dependencies, and guard obligations |
| `var_escape`, `var_observability`, and place facts | Dead-store/load-forwarding and chain-fold suppression, plus diagnostics | Frame-private and materialisation premises; neither fact alone proves frame elision |
| Interprocedural summaries and call-site evidence | O103 and unused-procedure/call analyses | Binding-safe direct callers and joined actual types/ranges |
| GVN/PRE/LICM findings | O105/O106 suggestions | Not consumed |
| DCE/dead-store findings | O107–O109/O112/O126 suggestions and Explorer reporting | Not consumed |
| Liveness results | Dead-store reporting and slot coalescing | Not consumed by the common AOT plan today; liveness cannot substitute for escape, frame-observer, completion, or deoptimisation proof |

`PassContext` scratch state and `Optimisation` edit groups remain owned by the
source optimiser. Semantic AOT owns typed evidence, decline reasons, guard
dependencies, and slow-path/materialisation obligations. A backend consumes an
immutable selected plan; it must not reinterpret an O-code as execution
authorisation.

## Remaining shared-utility debt

These are consolidation targets, not permission to broaden a proof while
moving code:

- `common_aot_plan` has a local function iterator although
  `CompilationUnit::functions` already supplies deterministic traversal.
- Direct-call collection and native-integer caller recovery traverse the same
  CFG/SSA statement again. Nested command parsing is already shared through
  `value_shapes`, but the call-site/actual-value carrier should become one
  common executable-word fact rather than two walkers over flattened text.
- `native_integer_proof` repeats interval join, finite-bound, checked-add, and
  `i128`-to-interval helpers because the corresponding `intervals` operations
  are private or narrower. Those operations should move to the central range
  lattice before another numeric consumer appears.
- `intervals` still has its own radix/literal parser, while native proof uses
  the dialect-aware Tcl expression conversion policy. Centralising literal
  conversion is required before interval seeding itself can carry
  version-sensitive numeric authority.
- The Explorer liveness dead-store detector and optimiser O109 elimination
  deliberately answer different questions, and slot allocation has a separate
  name-level liveness representation. They should continue sharing SSA, place,
  and observability primitives, but their outputs must not be treated as
  interchangeable.

## Soundness rule

Missing alias, frame, dispatch, completion, trace, or world-state evidence
causes a pass to abstain. Purity alone does not authorise command-call CSE or
code motion. Optimisation findings are facts and edit plans; consumers do not
reconstruct pass logic.

## Related

- [Compiler pipeline overview](compiler-pipeline-overview.md)
- [Common semantic compiler contract](common-semantic-compiler.md)
- [Explorer coverage contract](../contracts/explorer-compiler-coverage.md)
