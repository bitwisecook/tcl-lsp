# W210 read verdict: one decision per read

W210 warns that a read may find its variable absent. W213 warns that an
`unset` without `-nocomplain` may find no variable to destroy.
For reads represented in the CFG, both use
`Analyser::read_verdict` in
`rust/tcl-compiler/src/analyser/diagnostics/dataflow/read_verdict.rs`.

Before this, the question had two answers. The def-use pass
(`emit_read_before_set_diagnostics` with `record_chain_w210_uses`) decided
statement reads, and a second pass (`emit_return_phi_undef_w210` with
`return_read_fires_w210`) decided `return` value reads with its own copy of
the name rules. Each fix landed in one of them: #2827 (an `unset` after an
`info exists` guard), #2845 (a literal element no write made), #2863 (the
variable of a loop over an empty list), #2871 (a merge after code the module
cannot see) and #2885 (a computed `upvar` target, which the `return` pass
had missed). The two copies drifted; #2885 was a drift.

## Shape

- `ReadFrame` — what the verdict reads about the function, built once by the
  dispatcher (`emit_cfg_ssa_diagnostics_for_function_full`): the frame
  (initial global or a procedure), its global and scope aliases, its
  parameters, the names bound at entry (`extra_known_defined`), the
  executable blocks, the `UndefSuppression` facts, and code the module
  cannot see as `FunctionUnit::unseen_effects` reads it under
  `Policy::Lenient` ([unseen-effects.md](unseen-effects.md)).
- `Read` — one read: name, SSA version, block and statement index (-1 for a
  terminator), the statement or terminator, its span, its `UseClass`, and
  the def-use chain that recorded it (`None` for a `return` value, which the
  chains do not record).
- `Verdict` — `Silent`, `ReadBeforeSet(Existence)` (W210), or
  `Destroys(Existence)` (W213).

`emit_read_before_set_diagnostics` is the only emitter. It enumerates every
read the chains record and every name a `return` value reads, puts each to
the verdict, and anchors the diagnostics: W210 once per variable at its
earliest statement read, else at its first `return` read; W213 at each
destroying read.

A literal callee with an unenumerated global effect can supply an entry
binding to a later read in the global frame. A retained procedure whose
definer may have been computed can reach its caller's frame. The CFG
records these effects for direct invocations at the dispatch point, after the eager words.
W210 consults the sites when the call precedes the read on every path.

## Caller-frame scripts

The registry can select an ordered script sequence for a resolved
invocation. The tcltest spec supplies the setup, body and cleanup positions
for its positional and option forms. The option form uses the last occurrence
of each phase. The analyser resolves imported and qualified names through
the positioned command binding. An import that may not have been made, as in
`if {"::tcltest" ni [namespace children]} {…}`, still selects the scripts when
nothing else in the document binds the name: without it the call fails.
A file with no import at all, which another file sources, gets the general rule
for an unknown command: a read that nothing in the call precedes is reported.

`ordered_scripts` starts from the caller's existence facts at the call site.
It follows eager words before the scripts, the body after normal setup
completion, and cleanup from the states that reach it. A bracket in those words
keeps the call from being replayed unless every command in it is a builtin
without effects (`-result [list ok x]`). Each reported read
carries its source span. The emitter includes these reads in the same W210
selection as CFG reads, replacing the collapsed uses at the projected call.
Eager reads use the caller state before synthetic effects that may change
the place. A may-bound fact alone does not report when the reaching binding
has no undefined origin and no intervening clobber. A direct, trusted
condition can also use the registry's guarantee about outputs written on
a truthy result. Only the selected branch uses that guarantee. Where a
variable trace, or a change to commands it cannot name, keeps the walk from
proving that the builtin ran untraced, the outputs are unproven rather than
missing; a command the module rebinds by name gives no such guarantee.
A place bound before an earlier selected call in the block stays bound for
the later one's words unless that call's replay unbinds it. Where a call or
barrier between them has no replay to consult, the place is unproven. A
place never bound stays missing past calls whose replay leaves it alone.
The host can skip a test, so its writes are possible bindings for a later
selected call in the same block. An intervening write or clobber can
invalidate that evidence. An explicitly constrained test supplies no
bindings to later calls. A host in a loop is replayed twice: the first replay
finds the places the loop's own statements and scripts bind, and in the second
a read that the first pass may skip takes such a place as possibly bound. A
read every first pass makes gets no such reading. Its own scripts run only where the constraint
holds, so a read there of a variable the constraint may rest on is unproven
(`ordered_guards`): the registration's value, or a variable or procedure
that value uses, uses the variable. Code behind a condition constant in
itself gives no such evidence; code behind an existence test does, since
that is what is in question. The walk is a dependency search, and it evaluates
only what decides a registered `expr` or `catch` outright: a constant operand
(`[info exists x] || 1`), a comparison of a 0-or-1 operand with 0 or 1
(`[info exists x] == 0`), and a caught script that is certain not to complete
(`[catch {expr {[info exists x] + [error e]}}]`), whose value is discarded.
An `expr`, a `subst` template or a caught `expr` whose only substitutions are
that query and constant commands is worked out for both answers
(`1[info exists x]` always holds, `[catch {expr {1/[info exists x]}}]` only
where `x` is unset).
Where it cannot tell which value is in force it stays silent: a
value only one branch replaces, a write an earlier command in the same `catch`
or template may prevent, or one element of a list or dictionary.

A script in a test body that names its frame (`uplevel #0 {…}`) runs in place,
as the body has the global frame. Inside a `catch`, each command of it that may
fail also leaves by an error, with the facts before it. A script of another
namespace is not walked: what it may write by a full name is unproven, unless
the name was unset and the script, which writes through no link or procedure,
may leave it so (`Guards::may_leave`).

A registration replaces the earlier ones where it is certain to be made and
its name is known: spelled out, held by a variable with that one value, or
folded from a constant command (`[format c]`). Besides the document's own
commands, that holds for one a procedure always makes, when a command of the
document's own calls it without arguments, and for one in a phase of an
earlier test that has no constraint. One in a quoted script counts too where
its words read the same without their escapes
(`expr "\[testConstraint c \"1\"\]"`). The walk does not look through
command aliases, renames, traces or sourced files. A constraint that holds only where the
variable is unset, or that says nothing of it, leaves the read alone, as does
an `||` with such a side or an `unset` of the variable after the
registration. The walk uses the registry's ordered output stores
for literal invocations and its clause grammar for local bindings. Dynamic
script text widens the script's existence state.
Conditional bindings and unresolved aliases widen the affected place.
An opaque write widens the frame after its eager words have been read.
An immediate caller-frame body without an execution plan also widens the
frame, once the invocation's eager words and by-name operands have been read.
The walk reuses the expression owner's edge facts for a positioned, trusted
existence query about one local. A command that may change dispatch ends that
proof. A literal list-loop body runs only when a list is nonempty. The walk
applies a conditional loop's true edge at body entry and its false edge to
the skipped-entry route. Reachable breaks carry their own existence facts.
A loop that is not proven to run is taken to, as rule 5 takes a CFG loop: a
place every pass binds is unproven, not missing, on the route that skips it.
A `break` is taken to end a later pass than the first in the same way, unless a
literal list gives the loop one pass or the first pass may reach the `break`:
the values of a literal list say so (`FirstPass`), or the condition asks
only what nothing in the program decides, such as `[clock seconds]` (`is_steady`).
A loop over literal lists that give it two to eight passes is then read again,
one pass after the other, with what its variables hold on each
(`Reads::each_pass`). That reading reports nothing. It settles the places that
it leaves bound or unset and the first one left in doubt, as in
`foreach x {1 2} {if {$x == 1} continue; set v 1}`. Long bodies are left out
(`MOST_PASS_TEXT`, `MOST_PASS_PLACES`), and loops inside share what the outer one may read.
A condition the literals set before it make false gets no such reading, nor
does a loop that is a command substitution's own command (`[while {$c} {…}]`).
An isolated top-level script can omit the normal successor of a direct
continuation loop when the lexical termination check proves repetition.
This proof also requires trace absence from the module and the selected
scripts. Another test host or a cleanup phase leaves trace presence unknown.

In the root frame `x` and `::x` are one variable, so the replay keeps them as
one place, and `ordered_entry_existence` asks after both. A test body runs in
that frame, and may be the only code that uses one of the spellings, which the
pairing of the names SSA holds (`root_frame_peers`) then cannot see. A
procedure's `x` stays its own.
`ordered_links` holds the variable links (`upvar 0 x z`) the function and its
scripts make, so a write to `z` writes `x`. A link to a computed name, or one
only some paths make, may reach any place.

A `namespace eval`, `namespace inscope` or `uplevel #0` script in the root
frame runs in a frame of its own and may still set the root's variables
(`set ::x 1`, a sourced file, a procedure that does so).
`Guards::script_elsewhere_may_set` answers that per name, for a read in a test
script and for any other read of the root frame. A script that cannot set the
name leaves the read's fact alone: a bare name in a namespace's script creates
no global (`namespace eval q {set x 1}`), and `uplevel #0 {…}` answers only for
the names it or a procedure it calls writes. One that sources a file, or writes
a global by a computed name, may set any. Such a script counts wherever the
document runs it before the read: as a command, or in a substitution or an `if`
condition.

A script that only may write the name does not silence the read either, as in
`uplevel #0 {foreach a {} {}}`, which warns as it does without `uplevel`. The
solver runs the part of the script that is in the root frame, after the
constants it reads, with the name unset (`Guards::command_may_leave`). The read
stays silent where the solver cannot follow a command that names the variable,
where a loop may write it, and where a bracket does. A procedure the script
calls counts if it writes the global, not a local of the same name, or if it may
write its caller's variables. One that reaches those only by names its caller
gives (`upvar 1 $n q`) counts for these alone.

The blocks of a function do not show an `unset` in another frame
(`set ::a 1`, then `uplevel #0 {unset a}`) or in the body of `dict with`. Where
a function has one, its code is read in order (`SettledReads`), and a read of
what that `unset` removed warns. An `unset` by a bare name in the script of a
namespace is left out: it reaches a global in Tcl 8 only. A `while` whose test
the solver cannot decide counts as run in such a script
(`uplevel #0 {while {[llength $argv]} {set a 1}}`), as `for` and `foreach` do
anywhere, and stays silent though Tcl raises.

A link gives no value (`uplevel #0 {upvar 0 b a}`). It answers for `a` only
where something ahead of the read may write `a`, `b` or another name the
document's links tie to them (`Guards::sets_through_links`), and so does one in
the script of an opaque `catch` (`Guards::caught_link_may_set`). In a procedure
a caught link counts as a possible value, unless its script runs in another
frame (`catch {uplevel #0 {global a}}`).

The name behind a link of the root frame is judged the same way: after
`upvar 0 b a`, a read of `b` is silent only where something may write one of the
two first. A procedure whose scripts only link does not count as one that may
write its caller's variables. Three forms stay silent, though Tcl raises: a
link to an array element (`upvar 0 b(k) a`), a link whose target the procedure
gets as an argument (`upvar #0 $n a`), and a name the body also spells
absolutely (`global ::a`).

A script that runs before a read, in an earlier test, may have bound the name
it reads (`Replays::may_have_bound`): where it bound that name, or may write any
name because it sources a file, evaluates computed text or names a variable by
a computed word. One that writes `a(k)` says nothing of `a(z)`. A later `unset`
of the name, in either spelling, or of its array ends that.

A test that calls a procedure of the document which may use its caller's frame
(`upvar`, `uplevel`) may have any variable bound after the call
(`Guards::procedure_reaches_caller`). Any other procedure may write only the
globals its text sets by name or through a link (`Guards::written_by_call`).
A script that a test runs in the global frame is replayed in place, as the test
runs there too. What one in a namespace or an anonymous procedure sets by a
full name or a link is unproven afterwards (`Guards::written_by_command`), and
so is what a stored script (`after 0 {set x 1}`) sets, as any later command may
enter the event loop. `vwait x` leaves `x` unproven.

Outside tests the solver decides, and it knows neither the passes of a loop nor
the code a `trap` takes. Before the first warning of a function its code is read
in order once, as a test's is (`ReadState::settled`). A read is silent where that
finds the variable bound and only a loop read pass by pass, or a `trap`, showed
it (`ReadOrder::settled`). Nothing else of that reading counts.

An error stops a script where the analysis knows it is raised, and carries its
`-errorcode` where the words of `error` or `throw` or a division by zero give it,
so a `trap` that names it takes it for certain. A command the document doesn't
define may fail too, but a cleanup reads what the setup and the body set as if
it had not, and a variable whose bare name it is given is unproven after it.

The words of the test itself are substituted first (`-result [list 1]`), and
the scripts start from what they leave.

A write through one spelling answers for the other only where every path makes
it: `if {$c} {set ::x 1}` leaves `$x` to what `x` itself says.

## The rules, in order

1. **Computed-name writes.** A function that writes a name it computes
   (`set $n v`, a callee's `upvar` to a computed target, a callee running a
   computed script in its caller's frame) may define any local: every read
   is silent (`UnseenView::may_write_by_name`). A callee whose caller-frame
   script spells every name it writes (`uplevel 1 [list set from 1]`) sets
   those names, which its call's `defs` carry, and no other unless code the
   module cannot see shadows one of its commands; the lenient view counts
   no write by name for it, so a read of any other name keeps its verdict
   (C214).
2. **Not a read.** A brace-quoted mention (`UseClass::Quoted`) reads nothing.
3. **Undef origin.** The read's version must reach one: the entry binding
   (a chain whose definition is `DefKind::Parameter`), an `unset`-killed
   version, a literal element the rung holds unbound
   (`existence_query::element_key`, #2845, with no `array default`), or a
   phi that can reach one (`UndefSuppression::can_undef` for a chain read,
   `phi_can_undef` for a `return` read whose binding is not the entry one).
   A version with none is read only through a same-frame link fact.
4. **Frame-bound names.** Silent for a parameter, a scope alias, a
   qualified name, a name bound at entry, a `dict with` key or alias tail
   (`UndefSuppression::suppresses_read`), an element of an array something
   may fill. An `unset` of the version and a same-frame link fact override
   the conservative ones. A lazily read startup binding (`tcl_precision` on
   8.x) is silent after `unset`.
5. **Writes on the path.** Silent where the path writes the name out of
   SSA's sight: past a preserved definition on a route the solver never
   runs, after a loop that may run and assigns it each pass, after an `expr`
   substitution or a known `dict with` key that writes it, and, for the
   entry version, after code the module cannot see that runs first on every
   path (`ran_before_must`, #2871).
   A name a procedure writes through `upvar` from inside a `catch` or `try`
   is not proven unset after it: the edges by which the body fails carry no
   undef origin for that name (`caught_callee_writes`, #3084). This needs a
   callee that certainly binds the name where its summary says anything of it.
   A command of the body that never completes ends what it reaches, and a
   later `unset` there takes the name back. A handler of a nested `try` counts
   for certain only where it takes the completion code its body is known to
   leave with. A constant that the first commands of a caught body set is
   there wherever the body stops (#3559).
6. **Links and elements.** A link-only read reports only where the link
   fact is `Unbound`; a literal-element read only where the rung holds the
   element `Unbound` and no whole-array or computed write may define it; a
   whole-array read of an element's base is no read of the element.
   `$m` where only elements of `m` are set fails in Tcl with `variable is
   array`: the variable exists, so that is no W210 (#3143). `$m` where nothing
   sets `m` or an element of it does report.
7. **The statement tolerates absence.** A body-local write in an opaque
   script, a synthesised effect statement, the existence query's own word,
   an absent-tolerant argument (`Traits::TOLERATES_ABSENT_VAR_READ`), an
   `expr` guard, or the region of an `info exists` guard — unless the rung
   holds the place unbound there after the guard's test found it possibly
   bound, as after an `unset` in the guarded body (#2371, #2827). A `proc`
   with a computed name does not cancel the guard, though it may replace
   `info`; a computed `rename`, delete or alias does (#3644).
8. **Destroying reads.** A `Traits::DESTROYS_VARIABLE` command is W213's:
   nothing with `-nocomplain`, nothing for an eager startup binding, nothing
   for a lazy one an earlier read in the block materialised.
9. **Self-initialising reads.** `lappend`, `dict set`, an `incr` of its own
   target, an embedded cell update, and a startup binding read nothing
   absent.
10. **The rung has the last word.** The read reports only where
    `FunctionUnit::existence` holds the place `Unbound` or `MayBound` before
    the statement (or at the block's exit for a terminator); `Pending` and
    `Unavailable` report nothing.

Rules 1–7 only silence and 8 decides W213, so their relative order matters
only at 8: every silencing rule above it also silences W213.

## Two variables that are set together

Before a read reports, `joint_existence.rs` follows the variable together with
each one that an `info exists` in the function tests: which of the two can
exist, as a set of four cases per block (#3814). A store or an `unset` moves the
cases, a guard's edge keeps those with its variable, and a failing command leads
to all four. The read is silent where its variable exists in every case. It
reports as before where a link, a computed `unset` or a script may change either
variable unseen.

## Reads after a same-frame alias write

The replay of a call's words (`ordered_scripts`) follows the variable links
the function's own statements make. A write through `alias` after
`upvar 0 target alias` sets `target` for every later word of the same call,
condition or `return`, and the other way round (#2658, #3124). Links to a link
and to an array element count.

The replay needs to know the place behind each linked name. Where the function
also has a link that leaves the frame (`global`, `upvar 1`, a computed target),
or the module may trace a command or a linked variable, its calls are not replayed and the statement's own verdict stands. In the
straight-line start of a procedure, a constant `if` included, the link facts of `same_frame_links` give
the state of a linked name before the call. Elsewhere a name an earlier
statement may have written through a link is `Pending`, and silent.

Those facts also cover the reads before a link (`puts $w; set v 1; upvar 0 v w`)
and a link to a namespace variable (`upvar #0 g w; unset ::g`, `global`, `variable`), where the module has no
trace. What holds of a global ends at any call that may run other code (#3677).

## Errors a script caught

A command that fails sets `errorInfo` and `errorCode`
(`SpecialVarSpec::records_errors`), so a read at the top level reports only
where no caught error is certain to come before it (#3663).
`Guards::error_was_caught` decides it from the source: the script of a `catch`
or `try` that may fail has set both for the rest of the script it stands in,
and beyond that where the command around it always runs that script. A
procedure that always catches an error counts at its call. An `unset` of the
variable ends it.

A script cannot fail where it holds only literal `set`s, commands the registry
evaluates as written, and a `return`, `break` or `continue`. So a read after
`catch {set y 1}` still reports. What an arm of `if` or `switch` or the body of
a loop catches is not taken to hold after it, and neither is an error an event
handler or the auto-loader meets.

## Caught scripts of the global frame

`uplevel #0 {…}` and `namespace eval` at the document's own level run their
script in the frame they stand in, but they hide its writes from the control
flow: an error before a write leaves the global unset, and what the program does
with that error decides whether a later read may find it so (#3673).

`Guards::plain_form` therefore writes such a script in the place of its command,
padded with spaces so that every offset stays the same, and
`judge_caught_scripts` analyses that text as it would the document. Its answer
replaces the first one for the globals those scripts write, and for nothing else.
A name is left out where a frame command that cannot be written in place
mentions it, or where a `namespace eval` script spells it without `::`.

Where the condition is the answer of a `catch` itself and a command that may fail
stands ahead of the write, `dataflow/failed_catch.rs` gives the name the value
from before the condition on the branch taken after an error. Only a read that
either answer leads to sees it, and a write in a loop, of a procedure, or one a
success may skip too, still counts as made (#3673).

The first write after `trace add variable x write` counts as an `unset` where the
trace's command surely unsets `x` and only builtins stand between the two
(`dataflow/write_traces.rs`, #3126).

The control flow takes the writes in the `catch` of a condition to happen. Where
the command that holds that `catch` does nothing that matters to a read
(`if {[catch {…}]} {puts bad}`, `Guards::idle_host`), the read that was reported
before stays reported if the `catch` alone would give it, or if the handler
unsets the name. A `continue` or `break` matters up to the end of its loop, and
beyond it where the loop ends only once the script succeeds (`while 1`). A
command that tests a variable holding the outcome counts like a handler.

A read is also kept if it would be reported where the script succeeds: the
script stands before the command and the bracket becomes `0`, so
`if {[catch {…}]} {exit}` hides nothing that the script may leave unset by
itself. `Guards::success_leaves_unset` answers that for one name from the script,
the command and those behind it that test the outcome, so most documents need no
other analysis. The rest share one text (`PlainForm::succeeding`), as do the
reads that need the same commands reduced (`PlainForm::bare_texts`): the number
of analyses does not grow with the number of scripts. A `regexp` on unknown text
counts as a write only in the plain script, so names that only such commands
write are asked of the command as written, too.

In a test, the walk runs the body of `dict with` or `dict update` itself where it
knows the dictionary (`dictionary_body`): the keys are bound, and a variable that
`dict update` names for a missing key is unset. A stub with `-frame none` writes
only the variables it is given (`declared_command`).

## Bodies that always run

The body of `time`, `dict with` or `dict update` runs in the caller's frame
whenever the command does. `Analyser::body_sets` (`body_writes.rs`) takes a name
as set after it where the existence solver finds it bound at the body's end
(#3677). The registry says which bodies those are: script timing
`SameInvocation`, or a clause that is `Always` run. The command must precede the
read on every path and come after what last made the variable, and no later body
of this kind may unset the name.

## Words a procedure never looks at

A braced word given to a procedure of the module is text until something
evaluates it. Where the interprocedural summary shows that the procedure never
reads that argument, a read inside it does not happen and gives no W210
(`only_in_unread_arguments`). `args`, `uplevel`, `info level` and any call the
summary cannot follow count as looking at every argument. So does a call with
the wrong number of words, which reports although the call fails first.

The same holds for an argument whose every mention in the procedure is the body
of a definition (`proc $name $params $body`): that body runs later, in a frame
of its own (#3593). It also holds for an argument that is only stored in a
variable (`lappend Passes $body`), where no other code of the file that mentions
the variable may evaluate a script. A definition with stored words is no such
code. A procedure with a command substitution is not followed.

## Procedures whose text states a computed command

A procedure with a computed command may write any variable, so after a call of
it every global read is silent. Two forms say more (`cfg_builder::
stated_commands`, #3142):

- `set c set; $c absent 1`: every `set` of `c` gives it the same bare word.
- `proc run {args} {eval $args}` or `{*}$args`, called with bare words only.

The body must be a straight line of registry commands. Where the commands so
read write no variable of another frame, the call is listed in
`cfg::Function::own_frame_calls` and the lenient view of unseen code leaves it
out. `global`, `variable`, `upvar`, `uplevel`, a `::` name or a call of another
procedure keeps the call unseen. The optimiser never uses this: a trace may
change the variable first.

## Scripts a procedure builds for its caller

`uplevel 1 [list set from $from]` sets `from` in the caller and nothing else:
`list` quotes the value, so the script reads it as one word. A word with a
computed value is therefore an unknown value to the summary of the procedure
(`UpvarInfo::caller_frame_spelled_writes`), and a read after a call of it is
judged as after `uplevel 1 {set from 1}` (#2290). A computed word that names
the command or a variable, an expansion, and a script the call joins itself
(`"set from $from"`) still leave every name possibly set. A rewrite takes the
call to write any name in each case.

Two existence proofs hold across such a call: `set new [expr {![info exists
x]}]` with a later `if {$new}`, and the last test of a chain under
`if {[info exists a] || [info exists b]}`. They need only that no statement
between the two tests may set or unset the names, so a computed name elsewhere
in the function does not end them.

## Scripts known only at run time

A script that is data (`catch $s`, `if {$c} $s`) may set any name, so a read it
may precede is silent (`UnspelledSites::may_supply`, #3724). An `unset x` that
always comes after a script ends that for `x`, also one inside a `catch`, which
the root frame keeps as one statement (`names_left_unset`). A script
that only comes later in a loop does not count for a read, or for a `catch
{unset x}`, that every first pass reaches before it.

A script that `list` builds spells its command, so it may only write what that
command does (`ScriptWrites::Names`), whether it is run by a statement, in a
condition or as the body of a loop, joined by `eval` or run in another
namespace: `catch [list set b 1]` silences a read of
`b`, `catch [list incr z]` and `catch [list puts $c]` do not. `[list $c x]` and
`[list {*}$c]` may write any name, and so may a script in the brackets of a
statement (`set r [catch [list puts $c]]`). A script that
`namespace code` wraps counts as `namespace inscope` with it does: for the names
it sets at the top level, for none in a procedure. One that is only unset does
not count. A procedure or a package's command
counts as in `catch {cmd $c}`: for the names it is given or its summary states,
and at the top level for any name where it always runs first.
A `try` with such a clause is kept as one statement. What its body and its
`finally` set in any case (`try {set b 1} finally [list close $f]`) is stated
after it, as is the name that `{*}[list set b 1]` sets
(`variables_set_in_any_case`).
A command that writes a computed name (`eval $s`, `set $n 1`) has a place too
(`UnseenEffects::computed`): it silences the reads it may precede and those of
its own statement, not the whole function. Only an `unset x` that always runs
ends that, so `eval $s; if {$c} {unset x}; puts $x` stays silent.

This is a known limit: `catch $s; puts $b` and `if {$c} $s; puts $b` are silent
although the script may not set `b`, or may not run; `while` and `foreach` with
such a body are too. So is `puts $b` in a loop before `if {$i == 2} $s; unset b`,
and after `if {$n} {catch {unset b}}` with the script behind it. A read that no
such script can precede keeps its warning: `puts $b; if {$c} $s`.

## Scripts passed to a procedure

`proc t s {eval $s}` runs its argument in its own frame, so `set x 1; t {puts
$x}` fails (#2551). `script_argument_reads` notes each variable of the call
that such a braced script reads before it may set it.
`emit_script_argument_reads` then asks, in the procedure's own read frame,
whether anything may have set the name where the script runs. Other scripts and
computed names of the procedure count as they do for its own reads; the runs of
the argument itself do not. Silent are a name that the procedure's text uses
other than to read it, a script with a command that may set a name it does not
spell, and one that calls a procedure which reaches another frame.

## Inputs the verdict does not compute

- Existence facts: `FunctionUnit::existence` and the solver's guard regions
  (`SccpResult::guarded`, `guard_tests`).
- Element keys: `existence_query::element_key` (#2879).
- Unseen code: `FunctionUnit::unseen_effects` (S12). A name handed to a
  callee the module cannot see is answered per name by
  `interprocedural::collect_opaque_callee_name_args`, folded into
  `extra_known_defined` by the dispatcher, as
  [unseen-effects.md](unseen-effects.md) prescribes for `Policy::Lenient`.
- Names bound at entry: the dispatcher's `extra_known_defined` (procedures of
  the module that write a global, method instance variables, a
  `pkgIndex.tcl` `dir`, cross-event names of an iRule).
