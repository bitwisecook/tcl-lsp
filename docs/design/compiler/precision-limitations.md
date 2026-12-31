# Known precision limitations

Where analysis loses precision or an optimiser rewrite changes Tcl
behaviour. Each entry describes the behaviour, its consequence, and the
owning code.

- **Open** — an unmodelled case, including an incorrect rewrite where the
  comparison demonstrates one.
- **Accepted** — a deliberate conservative limit and its trade-off.

The reference interpreter is the pinned C Tcl 9.0.4 release, with other
releases named where behaviour is dialect-sensitive.

---

## Open — the interval domain covers only additive and multiplicative operators

`rust/tcl-compiler/src/intervals.rs` transfers intervals through `Add`, `Sub`,
`Mul`, and negation; comparisons yield the boolean interval. Division, modulo,
shifts, bitwise operators, and exponentiation all fall through to TOP.

That is sound — TOP is the conservative answer — and the extension is *additive*
precision with no false-positive risk, because a narrower interval can only
confirm an access in range where TOP already produced no finding. The cost is
that a genuinely out-of-range access computed through `/`, `%`, or a shift is
never proved out of range, so W230–W233 miss it.

Why it has not been done: the corpus impact is near zero. Clean libraries have
no provable divide-by-zero, and `$x % $n` narrowing to `[0, n-1]` can only
confirm what TOP already left silent. Correct interval arithmetic for five-plus
operators, including sign and zero handling, is real work for a gain nothing
currently observed motivates. Extend it when a concrete buggy-code case appears.

## Open — `Place::base()` discards dynamism

`Place::base()` (`rust/tcl-compiler/src/place.rs`) projects an `ArrayElem` or
`DictPath` place to its whole-variable identity by calling
`array_whole(name, ns, observed)`. That constructor takes only those three
fields, so the `dynamic` flag and `name_reads` on the original place are dropped.

`base()` is the join point of `overlap`, so a consumer that reasons about a base
place loses the knowledge that the name itself was computed (`set $X(k) …`). No
current consumer depends on that, which is why it has not bitten — but a future
one would silently lose the alias uncertainty rather than over-approximating,
which is the unsound direction. Carry `dynamic` and `name_reads` through `base()`
before adding a consumer that reads them.

## Accepted — dynamic array-index reads are suppress-only

`set a($i) 1` reads `$i`, and tclsh errors when `i` is unset, so in principle the
index variable belongs in the SSA use set and a never-set index should fire W210.
`rust/tcl-compiler/src/place_bridge.rs` does record the index read as a place, but
that recovery is used **only to suppress** dead-store and unused findings; it is
not promoted into read-before-set or shimmer.

Promoting it is sound in the abstract and net-negative in practice. A dynamic
array index in real code is almost always a loop or conditional variable
(`set arr($key) …`, `set DATA([list … $ip]) …`) that *is* set but not *provably*
so, so promoting the read surfaces the pre-existing loop-carried read-before-set
limitation on the index variable, and turns the index into a tracked use that the
shimmer pass then reports on. A genuinely unset index is a rare typo. The
suppress-only direction is the safe one and stays.

## Accepted — class registration is not execution-aware

`handle_oo_class_command` (`rust/tcl-compiler/src/analyser/handlers.rs`)
registers a class from the syntactic form of its creation command, with no gate
on whether that command can ever run. A class created inside `if {0} { … }` or
inside a proc that is never called does not exist at runtime — tclsh errors
`invalid command name "Foo"` on any use of it — so the over-broad registration
masks a genuine diagnostic.

The precise alternative cannot be built from static information available here.
Nothing statically distinguishes "never reachable" (`if {0}`, an unrun proc) from
the *dominant* deferred-but-does-run pattern: classes defined inside a proc that
is called, inside a `namespace eval`, or under
`if {[package vsatisfies …]} { oo::class create … }`. Real corpora are full of
the latter. Narrowing registration would drop known-class status for legitimate
objects and fire W307/W308 false positives across them, to catch the rare
never-run-class typo. A sound fix needs interprocedural call-reachability — does
this definition ever execute? — which is a much larger effort for a low payoff.

The conservative register-anything-defined behaviour is the right trade-off.

## Accepted — a regexp match past the dissector's cap declines rather than approximates

`tcl-regex`'s dissection walks a repeat's iterations and a
concatenation's items in loops with a backward finish table, skips a
subtree without a capture, and closes an unbounded repeat's reach with a
worklist — but it still stops rather than approximate once a pattern's
structure exceeds its depth cap, and the engine's own fuel and depth
limits (`ExecLimits`) can also stop a search outright. Each of the three
ways the engine can finish — `Matched`, `NoMatch`, or `Stopped` — is
answered honestly: a stopped search is never folded as a no-match. The
analysis declines, while `regexp` / `regsub` / `switch -regexp` / `lsearch
-regexp` in the project runtime raise
`error while matching regular expression: …`.
These are the project engine's limits; C Tcl may complete the same match.

The caps bound analysis and runtime work. Raising them permits more work
but does not make the stopped result knowable. Every release the profile
spans must agree on a folded answer; a capture that remains undecided on
one release cannot be published as a common result. The `AnalysisMatch::charge` bound keeps a
compile's cost proportional to its declared length squared, and the
pattern cache is bounded (4 MiB, coldest evicted first) rather than
grown, for the same reason: precision here trades against the budget
every other route shares, not against effort available to spend once.

## Accepted — `upvar` alias identity is name-based, not relational

Two distinct local alias names can genuinely alias the same caller variable
(`upvar 1 $x date; upvar 1 $x date2`), but only when both resolve the *same*
`$x` — a relational fact the analysis does not track. `overlap`
(`rust/tcl-compiler/src/place.rs`) therefore keeps `UpvarAlias` ↔ `UpvarAlias`
of different names overlapping: rare, and sound in the suppress-only direction.

The consequence is a false negative rather than a false positive: a genuinely
dead write through one alias is not reported when an unrelated alias in the same
frame is read.

## Accepted — who observes a store is answered per name, not per path

`optimiser::StoreObservers` (`rust/tcl-compiler/src/optimiser/store_observers.rs`)
is the one answer to "may something other than this function's SSA reads see
this store?". Every rewrite that deletes, folds or moves a store asks it: O109
and O126 dead-store removal, the manager's const-dead-store coupling, O104 and
O130 chain folding, and O125 code sinking. Its name-level half,
`ObservedNames`, also feeds W211 and W220. `VarObservability`, which SCCP, O102,
type inference, sharing and the native-integer proof read, takes its root-frame
peers (`g` and `::g` in the root frame, #2305, and `g` with a link to it
however the link spells it, #3349) from the same module.
It also covers the root-frame globals the runtime writes as a script runs, such
as `errorInfo` and `errorCode` (`SpecialVarSpec::runtime_written`, #3355).

The name-level answer is flow-insensitive. A name any `global`, `variable`,
`upvar` or literal `trace` of the body binds counts for every store to it, and
so does a name any call hands to an `upvar` callee, or a same-frame alias
target, or a root-frame peer (`ObservedNames::reaches`). A store before the
alias is made, or one the callee never runs after, is kept all the same.

Code the module cannot see is read under `Policy::Sound` from S12's
`UnseenEffects`, with one positional refinement per rewrite. A dead store is
kept when such code may read the value it leaves, or a write trace such code
added may fire on it (`ran_before_may`). A chain is folded unless such a trace
may fire on its first store. A store is sunk unless such code may run after it
on a path that meets no sunk copy first, or such a trace fires on it
(`StoreObservers::unseen_observes_move`). A command substitution in the
decision's condition that runs unseen code blocks the sink; a call in the
branch after the sunk store does not. A callee that writes a name its summary
cannot state (`set ::$nm 7`) blocks it in the same places (#3441).

Before S17 code sinking asked none of these: it moved `set x 1` past `if
{[show x] eq "9"}` where `show` reads `x` through `upvar`, past a later `puts
$::x` at the top level, and past a command a sourced file defines that reads
`x` through `uplevel`. Chain folding dropped the intermediate store a sourced
write trace prints. The native-integer proof took a top-level caller's range
from `set d 2` though `set ::d …` later rewrote `d`.

## Open — a write inside some nested bodies is not recorded

`ir_helpers::variable_read_effects_from_commands` and the SSA's own use
scan see a nested command's read or write only where the lowering places a
synthetic statement for it: a condition's `<cond>`, a value word's or a
`return` word's own word effects (`<word-effects>`), and a host statement's
own uses.
A read is not lost with it: `script_mentions::ScriptMentions` records every name
a quoted, nested or computed script may read, and SSA keeps the store that
feeds it (#3162, #3132, #3159, #3131). Two reads escape it: the text a
variable holds for an unbraced `expr $s` (#3296), and an `upvar 2` in a
procedure an `apply` body calls (#3297).

At the global level a script reads this level's variables from any namespace or
frame, so there `ScriptMentions` also counts the bodies of `namespace eval`,
`uplevel #0` and `apply` (#3335). A command of such a script that Tcl does not
define, or one that computes a variable's name, may read any of them. A `proc`
body runs only when called, so a definition reads nothing.

A write in a script a substitution runs in this frame is recorded (#3271) where
the script's text is known, brace-quoted or a quoted word that substitutes
nothing: the protected script of a `catch`, the body of a `try`, an `if` arm, a
loop body, a `switch` arm, `time`, `eval`, `uplevel 0`, and the `[…]` regions of
a `subst` template. `set x 1; puts [foreach v 1 {incr x}]; puts $x` keeps its
store and prints `2`. Any of the script's commands may be skipped, so each place
it writes may keep what it held, and the statement reads that as well: `set c
old` stays ahead of `set r [catch {lassign {x y z} a b c} m]` where `b` may be
an array. A script that is run-time data (`[catch $script]`, `[if 1 "incr
$name"]`) may write any name, so it puts a barrier ahead of the statement, as
the statement form does. So does one whose word cannot be located (#3344): an
expanded word (`[if {*}$words]`), a computed option that may move the clauses
(`[switch $o a {…}]`), and a template that is computed or malformed. A name read in a script other than a protected one is
live and never read before set, because the script's own command may bind it
(`dict with`). A name that only a script here may set, and that some path
through it leaves alone, is still reported where it is read later: `set r [if
{$c} {set a 1}]; puts $a` is a W210, and with an `else` that sets `a` it is not
(#3404, `certain_writes.rs`). A script that is run-time data silences a read
only where it may have run before (`unseen_effects.rs`): `puts $a; puts [if 1
$script]` is a W210, and `puts [if 1 $script]; puts $a` is not. The same goes for
one that a command by itself or a condition runs (`if {[catch $script]} {…}`,
#3724). An `unset a` that follows it on some path to the read brings the W210
back. So it is for a command that writes a computed name (`eval $script`, `set
$name 1`), also inside a `catch`, but there only an `unset a` on every path to
the read does. A script for a named child interpreter writes nothing here.

In a file that redefines a builtin, a W210 or a T101 after such a script can be
missed: after `puts [catch {set b $a; set a 1}]` where the file has its own
`set`, or after a condition such as `if {[uplevel 0 {set a 1}] ne ""} {}` where
it has its own `if`.

Code a substituted command runs in another frame is read as well (#3347): a
lambda, a `-command` prefix, the body of an `uplevel #N` or a `namespace eval`
(`cfg_builder/nested_frame_effects.rs`). The names it spells may be written and
read. Where it links a name (`upvar`, `global`), selects a frame, or is
computed, the call is marked as unseen code, which may touch any name. So is a
call of `apply` whose lambda is computed, links a computed name, or calls a
procedure that reaches past its caller (#3297).

Inside a substitution these writes are still missed, and a rewrite can be wrong:

- a name the nested command binds itself: a loop variable, a handler variable,
  a key `dict with` unpacks (#3343);
- the text an unbraced `expr $c` or `while $c` evaluates (#3345);
- a variable a nested `global` or `upvar` links (#3346);
- a target spelled with a backslash escape, `[set \x6e 5]` (#3372);
- the path a nested `break` or `continue` leaves a loop by (#3371).

A `foreach` or `lmap` list word's own substitution is placed like a
`switch` or `catch` header's (`<word-effects>` ahead of the loop, #2262).

## Open — a statement's nested writes are evaluated for an assignment or an `expr` only

The solver evaluates the writes a statement's own `[…]` substitutions make —
the ordered evaluation state under `LocalWrites` — only where the statement is
an assignment of an expression, an `expr` on its own, or an assignment of one
command substitution whose command is on the expression engine's route or a
registry-owned one (`LatticeDriver::evaluate_embedded`): `set r [expr …]`,
`set a [incr n]`, `set c [catch {…} m]`. A `puts` argument, a `return`, a
branch condition and any other command's value keep the effect-free policy,
which declines a nested write that runs: `puts [expr {$x + [incr x] + $x}];
puts $x` folds nothing and forwards nothing past the statement, though it
prints `5` and `2`, `if {[catch {error boom} m]} {puts $m}` leaves `m`
unknown, and `set r [expr {$x + [incr x] + $x}]; puts $r; puts $x` folds both
reads. That is sound, and short of what the assignment form proves. An
assignment whose target word runs a command (`set a([incr i]) [expr {1+1}]`)
keeps the effect-free policy as well, since the evaluation covers the value
word only and Tcl runs the target's `incr` first (#2339).

Two shapes are left undecided as well. A nested command that reads a variable
no statement records as a use (`[string length $y]`, `[incr x $y]`) leaves the
expression unevaluated: the statement's word effects and the host record the
reads of the places the words write and of the expression's own variables, not
of a nested command's own words. And at a script's top level, where a `catch` stays one
call, `catch {expr {[incr x] + [error mid]}}` is not evaluated and leaves `x`
unknown; in a procedure, where the `catch` is lowered into blocks, the error
ends the evaluation with its prefix and `x` is 2.

Why it has not been done: the first shape needs the host statement to state
the reads of its own substitutions, which is more than a policy change.
Extend the host list, and the reads the word effects record, when one of
these is the motivating case.

## Open — a constant the solver proves at a φ is not inlined into a read

The proved-read rewrite (O100's "Inline the constant value of 'x' proved at
this read", `run_load_forwarding` in `optimiser/propagation.rs`) inlines the
value of a version a statement defines, and skips a read of a φ's version;
the name-keyed projection the other O100 forms read drops a variable whose
versions hold different constants. So `proc p {} {set x 1; catch {expr
{[incr x] + [error mid]}} msg; puts $x}` keeps `puts $x`, though `tcl
explore --show sccp` proves `x#3 = const(2)` there, the φ where the `catch`
ends; and `proc p {c} {set x 1; if {$c} {set x 2} else {set x 2}; puts $x}`
keeps it too. The branch folds read the lattice, so `if {$x == 2}` in the
read's place is decided (I230, O101). That is sound — the read stays — and
short of what the lattice proves.

Why it has not been done: the def-use consumer knows the φ's version, but
the rewrite asks for a defining statement whose span it rewrites, which a φ
does not have. Extend `run_load_forwarding` to a φ's version when a program
motivates it.

## Open — an element of a place a store preserved holds no value

`scan` goes on past a store it cannot make and preserves the place that store
failed on. The solver gives the definitions of that place's elements — the
fan of a whole-variable write — no value, since a definition takes only the
stores to its own place (`defs_from_placed` in `value_transfer.rs`). So after
`array set a {k keep}; set b old; catch {scan {1 2} {%d %d} a b}`, `$a(k)` is
unknown and `if {$a(k) eq "keep"} …` is not decided, where after `catch
{lassign {x y} b a}`, which stops at `a` and never reaches it, I230 reports the
condition always true and O101 folds it. Sound, and short of what tclsh
leaves.

Why it has not been done: an element's definition would take the stores to
its base where every one of them is a `Preserve`, a rule the driver does not
state yet for any command. Extend `defs_from_placed` when a program motivates
it.

## Open — a nested unbind's kill is not a definition

A nested `[unset x]` is recorded as reading the version of `x` it
observes — the fix every other existence-read position (a condition, a
value word, a `return` word) takes — but never as *killing* it. A killing
definition would have to sit on the synthetic statement the lowering
places **before** its host statement, so the host word's own reads would
see the killed version too: `set y $x[unset x]` would draw a spurious
W210 on `$x` and read no value, where `tclsh` 8.4.20 to 9.1.0 read `$x`
before the unset runs and then remove it, in source order within the one
word. `proc p {} {set x 1; puts [unset x]; puts $x}` therefore still
rewrites `puts $x` to `puts 1` (O102), where every release raises `can't
read "x"` on the second `puts`.

The suppress-only direction — an existence read keeps the store live,
never the reverse — means the unmodelled kill can only under-report a
read-before-set past a nested unbind, never delete a store a real read
still needs. Modelling the kill precisely needs a second synthetic
statement per nested unbind (one for the read it makes, ordered before its
host word; one for the kill, ordered after it), which no other existence
read needs and which the placement machinery does not have a slot for
today. Tracked as #2263.

## Open — a forward call keeps the unseen marker where the load may run its caller early

A procedure's transfer summary (`interprocedural/transfer.rs`) says what a
call to it does to its caller's places; without one the call widens every
place it may write. A body runs only once its procedure is invoked, so its
command bindings are the source-order timeline's from the first statement at
which the load may run it (`DefinitionReach::body_runs_after`, read from the
eager-invocation owner in `interprocedural/eager.rs`), or from the end of
the load where only a callback runs it (#2407). In

```tcl
proc twice {name} {upvar 1 $name w; bump w; bump w}
proc bump {name} {upvar 1 $name v; incr v}
```

`twice` calls `::bump` and has a summary, and procedures defined back to
back summarise under mutual recursion. The call keeps the unseen-call marker
(`SyntheticMarker::UnseenCall`), and the caller its widening, where the load
may run the caller before the callee's definition (by name, or by code no
name shows, which includes any command neither a module procedure nor one
the registry describes: a renamed or aliased procedure runs as such), where the caller's definition is one the load may not surely run
(nested, conditional), and in a module with any trace or any rebound builtin,
whose callbacks or typed statements the eager walk does not see.

Why the rest has not been done: those three cases need the eager owner to
see trace callbacks and the commands a rebound builtin's typed statement
runs; the rule is the definition point until it does.

## Open — an embedded call whose result its statement needs leaves its places unknown

A unit's lattice applies a callee's transfer summary to the places a call
names, a `[…]` command a statement's words run among them, but takes no
call's result: its values feed every rewrite, and a result exact only under
one call's arguments would let a fold drop the call. A
statement whose words need the result exactly — an operand of an `expr`, an
element of a `list` — is then not evaluated, and its word effects, the
places the call writes among them, take the generic answer: in

```tcl
proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
proc s {} {set m 2; set t [expr {[bump m] + $m}]; return $t}
```

`m` and `t` are unknown after the assignment in `s`'s lattice, as `m` is
beside a nested `incr` whose neighbour the run does not hold (§ *a
statement's nested writes are evaluated for an assignment or an `expr`
only*). `set r [bump n]` is evaluated, so there `n` holds the re-run's
value. O103's argument-sensitive re-run takes the call's result, so `[s]`
folds to 6, as tclsh 8.4 to 9.1 print. The answer is sound, and short of
what the re-run proves.

Why it has not been done: evaluating a statement's writes where its result
is not known is a change to the pair's evaluation for every nested command,
the registry's routes included, not the summary's.

## Open — a rebinding no command word names summarises no procedure

A procedure that names a builtin the module rebinds — a `proc` named like
one, a `rename` or an alias onto one — has no transfer summary, and neither
has a caller of it. The flow graph lowers a builtin to a typed statement
(`set`, `incr`, `expr`) with no call in it, so the summary reads the
procedure's typed-lowering inventory (`cfg::Function::command_binding_sites`
and the `expr` an `AssignExpr` fused) beside its calls, and a procedure that
names no rebound builtin keeps its summary (#2408):

```tcl
proc incr {args} {puts shadowed; return 0}
proc bump {name} {upvar 1 $name v; set v [expr {$v + 1}]}
proc c {} {set x 0; bump x; return $x}
proc user {} {set y 0; incr y; return $y}
```

`bump` and `c` are summarised and `puts [c]` folds to `puts 1`; `user` is
not. The source binding timeline takes `user`'s `incr y` as a call to the
module's `::incr`, as it takes a direct call, so `bump` in `c` still names
`::bump` exactly ([compilation-unit contracts](compilation-unit-contracts.md)).
A module whose rebinding no command word names — one whose subject the
scan cannot spell (`rename $old {}`), or a math function, which `expr`
reaches through its function-call production alone — still has no transfer
summaries at all (`ModuleCommandMutations::rebinds_an_unnamed_builtin`).

Why it has not been done: a math function's call is an `expr` operand, not
a command the summary's call walk visits, and a subject the scan cannot
spell may be any name.

## Open — a procedure that hands on a local linked to a place it cannot name has no transfer summary

A call's `Name` argument may name a place outside the caller's frame — a
qualified name, or a local the caller links to a namespace's variable with
`upvar #0`, `global`, `variable` or `namespace upvar` — and the caller's
summary states that place among the outer places it writes. A local linked to a place the summary cannot name — one of
two places, by the path taken, or an object's or a connection's variable —
leaves the procedure with no summary, and a call to it keeps the widening
every call to code the module cannot see has:

```tcl
proc bump {name} {upvar 1 $name v; incr v}
proc f {c} {if {$c} {upvar #0 g x} else {upvar #0 k x}; bump x}
```

The answer is sound, and only precision is lost.

Why it has not been done: a place chosen by the path is a set of places the
summary's outer writes have no form for, and an object's or a connection's
variable lives in no namespace a place reference names.

## Open — a procedure whose `upvar` level names no known frame has no transfer summary

A transfer summary's `Name` role is a place in the frame a level selects, and
the summary is applied at a call only for the caller's frame, level 1: a
procedure that links a local through `upvar` at a computed level, or at any
level other than its caller's, has none, and a call to it keeps the widening
every call to code the module cannot see has. The level word is read as the
registry's frame effect reads it — present by argument-count parity, its
value a `FrameLevel` — so in

```tcl
proc q {lvl a} {upvar $lvl $a b; set b 1}
proc c {} {set x 0; q 1 x; return $x}
```

`$lvl` is the level and `($a, b)` the pair, and `x` is unknown after `q 1 x`
in `c`'s lattice, though tclsh 8.4 to 9.1 leave it 1. The answer is sound,
and only precision is lost.

Why it has not been done: a summary per level would be context-sensitive,
the computed level a seed the call site supplies; one context-insensitive
summary per procedure is the rule.

## Open — a release-blind fold of index arithmetic declines

The shared index parser (`rust/tcl-cmd-core/src/index.rs`) reads an index as
the release it is given reads it, and the sums are 8.5's: tclsh 8.4.20 raises
`bad index "1+1": must be integer or end?-integer?` where 8.5 to 9.1 answer.
The compiler's `lindex`, `lrange` and `string index` / `last` folds
(`rust/tcl-registry/src/const_fold.rs`, `parse_index`, and
`commands/tcl/string_.rs`) name no release, so they answer only where every
release reads the index alike: `lindex {a b c} 1+1` no longer folds under any
dialect, where it folded to `c` before the parser told 8.4 apart (and, under
8.4, folded to a value tclsh raises on). The answer is sound, and only the
arithmetic's precision is lost; a route that names the release, as `string
range`'s and `string first`'s do, keeps it under every profile that names
one, and O129 and codegen fold through the route where a command
declares one. The integer range is the release's too:
`lindex $l 4294967295` is the last element up to 8.6, which wrap it to 32
bits, and past it from 9.0, so it folds under no dialect here; and a reading
no release decides alone declines on the routes as well — a magnitude from
2^64 − 2^32 + 1 to 2^64 − 1, which 8.4 and 8.5 read only where the host's
`long` is 64 bits, and an `end` offset 8.6 reads apart as a literal
and as a value.

Why it has not been done: the folds take no release until they move to
`VersionedConstFoldFn`, or onto routes of their own.

## Open — a non-ASCII value from an escape declines where source may read in the system encoding

`ConstOps::admissible_text` asks `SourceReading::round_trips` of an operand's
value, not of the source text it came from, so a non-ASCII value declines
with `ReleaseAmbiguous(SourceEncoding)` under 8.4–8.6 and in a file that
names no release even when the source spelt it as an ASCII escape:
`string length "\u12345"` is 2 and `string length "\u00e9"` is 1 under every
tclsh from 8.4.20 to 9.1.0, whatever the locale, yet neither folds under
`tcl8.6` or `tcl`. The answer is sound, and only precision is lost: a literal
the source spells with the raw bytes of `é` really is two characters to 8.x
under `iso8859-1`, and the operand carries no record of which spelling it had.
Both fold once the user declares the encoding (`tclLsp.sourceEncoding`).

Why it has not been done: the value lattice carries no provenance, so the
evaluator cannot tell a decoded escape from a decoded byte run.

## Open — the path routes answer only names every platform reads alike

The `file join`, `dirname`, `tail`, `extension`, `rootname` and `split`
routes (`rust/tcl-registry/src/value_transfer/path.rs`) answer a name only
where the Unix and Windows readings agree on every release: a
name with a backslash, a colon (a drive or a volume), a leading `//` (a share
root) or a `~` (a home directory to 8.x) declines with
`ReleaseAmbiguous(Platform)`, because no profile fixes the platform; `file
normalize`, which reads the host's working directory and its links, declares
`none (platform)`. So `[file dirname C:/proj/lib]` and `[file join ~ lib]`
fold in neither the lattice nor O129 nor codegen, though each reads one way
on the host that runs it; the language server's own path resolution
(`rust/tcl-compiler/src/auto_path_eval.rs`) keeps the host's reading for
them, waived as `irreducible`.

Why it has not been done: a platform axis a caller could fix — the language
server's host, or a profile pinning a target platform — would answer the
rest, and the evaluation page's contract keeps `PLATFORM` unsatisfiable on
the direct route until one exists.

## Open — most pure commands have no route and say why

Every command that declares purity has a route or an explicit `none` with its
reason (`docs/generated/value-transfers.md`), and most declare
`none (unauthored)` (`ROUTE_UNAUTHORED`, `rust/tcl-registry/src/value_transfer/builtins.rs`):
a value their words decide, with no route authored. Among them are commands
whose shared core the runtimes already run — `string compare`, `equal`,
`index`, `last`, `map`, `repeat`, `replace`, `reverse`, `tolower`, `toupper`,
`totitle`, `trim`, `trimleft`, `trimright`, `wordend`, `wordstart`, `is`,
`cat` and `insert`, `concat`, `join`, `lindex`, `linsert`, `lrange`,
`lremove`, `lrepeat`, `lreplace`, `lreverse`, `lsearch`, the read-only `dict`
subcommands, `binary encode` and `decode`, `tcl::prefix`, the `::tcl::mathop`
and `::tcl::mathfunc` commands — and tcllib's candidates for a proven route
(`value-transfers-migration.md` § *Third-party commands*, Tier 2), of which
only `base32` has one. Such a call folds only where a `const_fold` callback
answers it, through the constant-substitution engine (O129, codegen); no route
evaluates it in the lattice, so a value built from it is not a constant
downstream of the statement.

Why it has not been done: each route needs its differential against every
release's `tclsh` (or the package's own implementation); the classification
carries no route.

## Accepted — a route on a package's command assumes the package is loaded

The analysis reads a package command's spec wherever its name resolves,
whether or not the module requires the package (W120 reports the missing
`package require`), and its routes are no exception: `[base32::encode abc]`
folds to `MFRGG===` in a script that never loads `base32`, where the call
raises `invalid command name`. Every other descriptor of the command — its
arity, its purity, its roles — makes the same assumption.

Why it is accepted: a package is often required by another file of the
program, which a module cannot see, so gating each route on the module's own
`package require` would cost the folds of every library split across files;
the missing require is a diagnostic of its own.

## Open — a standalone expression fold drops its command wrapper

`optimiser::expr_simplify::try_rewrite_expr` uses the folded value as the
replacement for the whole standalone `expr` statement. `expr {2 + 3}`
therefore becomes `5`, which `tclsh` 9.0.4 rejects with
`invalid command name "5"`. In a procedure the same rewrite also loses the
implicit return value's executable command. Folding `[expr {2 + 3}]`
inside `puts` produces the valid `puts 5` instead.

The standalone rewrite must retain an `expr` command and render its result
as a valid expression operand, including string-valued results. Until then,
disable O101 when optimising standalone expressions.
