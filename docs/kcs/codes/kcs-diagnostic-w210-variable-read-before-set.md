# KCS: W210 — Why does the analyser warn about a variable used before being set?

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, liveness, dataflow

## Profiles

default

## Question

Why does the analyser flag a variable that is read before it has been assigned a value?

## Why

Reading an undefined variable causes a runtime error and stops the script.

## Symptoms

- A yellow squiggle under the variable reference, with the message "Variable
  'x' is read before it is set".

## Example that triggers it

```tcl
puts $x
```

The analyser reports **`W210`** on `$x`: nothing sets `x` before the read.

## Fix

```tcl
set x ""
puts $x
```

Assign the variable before using it.

## Existence checks are not reads

`[info exists X]` and `[array exists X]` test rather than read, so neither
raises `W210`. (A scalar `set X 1` makes `info exists` true but leaves `array
exists` false.) A check also narrows the branches it guards: inside
`if {[info exists X]} { … }` reading `$X` is safe; on the `else` side it is
still unset and still flagged. The narrowing holds through `&&` — inside
`if {[info exists X] && $ok} { … }` too — and lasts until a command the
analyser cannot see through, such as an `eval` of a computed script, may
have unset the variable again. An `unset X` in the guarded body ends it as
well: a read that always follows that `unset`, in the body or after the
`if`, is flagged. It narrows the procedure's own variables only: a global, a
variable reached through `global` or `upvar`, an object's variable or an
interpreter variable such as `errorInfo` can be set or unset
by any call, so a check on one proves nothing past it — reading one inside
`if {[info exists ::errorInfo]} { … }` is still not flagged, but a later
check on it is never folded. When existence is statically provable the check
folds to a constant and is reported as
[`I230`](kcs-diagnostic-i230-constant-existence-check.md) instead.

Only `info exists` and `array exists` narrow. The membership idioms —
`[info vars X] ne ""`, `[llength [info vars X]]`,
`[lsearch [info vars] X] > -1`, `[info locals X] ne ""` — and
`![catch {set _ $X}]` are not read as existence checks, so a read they guard
is still flagged when an earlier path can leave `X` unset:

```tcl
proc p {c} {
    if {$c} { set x 1 }
    if {[info vars x] ne ""} { puts $x }   ;# W210 — write [info exists x]
}
```

Write `[info exists X]` instead; unlike `info vars`, it takes the name
literally rather than as a glob pattern.

## After an error is caught

An error sets `errorInfo` and `errorCode`, also when `catch` or `try` catches
it. So neither is flagged at the top level after a script that may have failed:

```tcl
catch {open $path} fd
puts $errorInfo            ;# not flagged
```

It still is where no such script runs first, or where the script cannot fail,
as in `catch {set y 1}`. Tcl 8.4 sets both variables when it starts.

## Braces are not substitution

A word wrapped in braces is passed through exactly as written — Tcl performs
no `$` substitution inside it — so the names it mentions are not read there:

```tcl
puts {$y}              ;# prints the two characters $y; not flagged
puts {set y 1; puts $y}  ;# prints the line; not flagged
mydefiner ::a::b {optlist} {set y 1; return $y}   ;# not flagged
```

That holds for any command the analyser knows: the registry says what each
argument is, and none of them substitutes a braced word.

Two shapes are the exception, because the command really does evaluate the
braced word against *your* variables: an expression (`expr {$a + $b}`,
`if {$a} …`) and a body that shares your frame (`if`, `while`, `foreach`,
`catch`). Those are read normally and still flagged.

A command the analyser does **not** know — one of your own procedures, or a
definer from an undescribed library — is the middle case. Its braced argument
might be a script, and if the procedure passes it to something that runs it
with `uplevel`, it runs in your frame:

```tcl
proc wrapper {script} { real_worker $script }   ;# real_worker uplevels it
wrapper { puts $myf }                            ;# flagged: myf is never set
```

so a read there is still reported. The exception is a name the braced word
**binds** itself — that is the script's own variable whichever frame it ends
up in, and it is not flagged:

```tcl
mydefiner ::a::b {optlist} { set y 1; return $y }   ;# not flagged
```

"Binds" is whatever the registry says binds, at any depth: an output operand
(`ArgRole::VarWrite` — `catch … err`, `scan … out`, `lassign`, `incr`), a
loop's own variables (`ArgRole::LoopVarList`), and either of those inside a
nested body the registry marks as a script. All three names below are the
body's own, in a body no `set` opens:

```tcl
test one {a test} -body {
    foreach it $items { set last $it }
    catch {risky} err
    list $last $err $it                  ;# none of the three is flagged
} -result {…}
```

A braced mention does still count as *use* for
[`W211`](kcs-diagnostic-w211-variable-set-not-used.md) and
[`W220`](kcs-diagnostic-w220-dead-store.md): the text may be evaluated later,
so the assignment feeding it is not reported dead.

## Variables set inside a loop

A variable assigned inside a loop body and read *after* the loop is **not**
flagged, as long as the body sets it on every iteration:

```tcl
foreach item $items {
    lappend result $item
}
puts $result        ;# not flagged — assumed the loop ran at least once
```

The analyser assumes a loop that *might* run does run, matching how the code
behaves on real data. Two cases still fire:

- A **provably empty** loop never runs its body, so the variable is definitely
  unset: `foreach x {} { set y $x }; puts $y`, or a `while 0` / a `for` whose
  condition is false on entry. A `foreach` or `lmap` over a provably empty list
  never binds its own loop variable either: `foreach x {} {}; puts $x` is
  flagged, unless `x` was set before the loop.
- A read **inside** the loop body, *before* the body's own assignment, is a
  first-iteration read-before-set: `foreach x $items { puts $y; set y $x }`.

A body that assigns the variable only under an inner condition
(`foreach x $items { if {$x} { set y 1 } }; puts $y`) is also still flagged —
the variable can be unset even when the loop runs.

## Commands that set a variable inside a condition

A command that writes a variable named by one of its own arguments does so
before either branch of the `if` (or the first turn of the `while`) can run,
so the guarded body may read that variable safely:

```tcl
proc find {lst} {
    if {[set idx [lsearch $lst foo]] > -1} {
        puts $idx          ;# not flagged — the condition set it
    }
}
```

Which argument writes which variable comes from the command registry, so this
covers every command it knows: `set`, `incr`, `append`, `lappend`, `lset`,
`catch`, `gets`, `scan`, `regexp`, `regsub`, `lassign`, `binary scan`, and the
rest. `unset` is the exception — it removes a variable rather than creating
one, so a read after it is still flagged.

Tcl substitutes a command's words before the command runs, so a command does
not set a variable for its own `$` words. `append` alone may create a variable,
but `append n $n` reads `n` first:

```tcl
proc p {} {
    append log $log        ;# flagged — $log is read before append runs
    regsub b $n X n        ;# flagged — so is $n
}
```

A command the registry does not know counts too, once you declare its shape.
A `var`-role argument in a
[stub](../kcs-howto-annotate-commands-with-stubs.md) names a variable the
command writes, and the check reads that declaration exactly as it reads a
registry one:

```tcl
# tcl-lsp: stubs-begin
# tcl-lsp: stub fetch_row {table row:var}
# tcl-lsp: stubs-end

proc main {} {
    fetch_row t out
    puts $out              ;# not flagged — `fetch_row` writes `out`
}
```

## A `regexp` or `scan` that does not match still keeps what was there

`regexp`, `scan`, and `binary scan` leave a target exactly as it was when
nothing in the input reaches it — a `regexp` that does not match, or a
`scan` field past the point the input runs out. Reading the target
afterwards reads whatever was set before the call, not the call itself,
so the check follows the read back to that earlier assignment as usual:

```tcl
proc f {s} {
    set a before
    regexp {(x)(y)} $s a b   ;# a and b are untouched when $s does not match
    puts $a                  ;# not flagged — before is still there
}
```

Without the `set a before` line first, `$a` is still flagged: a no-match
preserves whatever was there, and an unset variable stays unset.

## A `dict with` or `dict update` body sees the keys the dictionary holds then

`dict with d {…}` sets a variable for each key `d` holds when the command
runs, and `dict update` sets each variable whose key `d` holds then. A
`dict unset` or `dict set` before the command counts:

```tcl
proc f {} {
    set d {a 1}
    dict unset d a
    dict with d {puts $a}    ;# flagged — d no longer holds a
}
```

When the analyser cannot tell what the dictionary holds, such as a
dictionary passed in as an argument, reads in the body are not flagged.

## Computed variable names silence the check

Tcl can compute a variable's *name* at run time:

```tcl
proc handle {name} {
    set $name 1        ;# sets whatever variable $name spells
    puts $foo           ;# not flagged — `$name` may have been "foo"
}
```

Once a proc contains such a write, no local in it can be proved unset, so
`W210` goes silent for the whole proc. Spell the name out to get the check
back.

## Each array element is set on its own

Setting one element of an array does not set another:

```tcl
proc p {} {
    set a(k) 1
    puts $a(j)          ;# W210 — only a(k) was set
}
```

An element a whole-array write (`array set a $pairs`), a computed one
(`set a($n) 1`), a linked array (`upvar`, `global`), an `array default` or a
call the analyser cannot see may have made is not flagged, nor is a read
whose element is itself computed (`$a($n)`), nor a read in a command whose words
substitute another command, which may set the element first
(`puts "[eval {set a(j) 1}] $a(j)"`). `array set a {k 1}` with a literal list
sets only the keys in the list, so another element stays unset.

## A procedure you call can set your variables

Tcl lets a procedure write its **caller's** variables, so a variable nothing in
your own code assigns can still be set by the time you read it:

```tcl
proc setdef {dictVar key value} {
    upvar 1 $dictVar d       ;# `d` is an alias for the caller's variable
    dict set d $key $value
}
proc build {} {
    setdef options name blue ;# creates `options` in `build`
    return [dict get $options name]
}
```

The analyser works out, once per procedure, which of your variables a call to
it writes, and treats the call as the assignment. That covers `upvar` with a
literal name or a by-name parameter, `uplevel 1 {…}`, and
`uplevel 1 [list set …]`, plus one hop of `uplevel 1 [list helper …]`.

Where the analyser has summarised the procedure, the call is the assignment the
summary states for each variable a by-name argument names, as the call leaves
it. A call that unsets the variable leaves it unset, so a read after it is
flagged; a call that sets it only on some paths leaves a variable nothing set
before the call unset on the others, and a read after it is flagged too — the
check has one wording, with no "may be" form:

```tcl
proc reset {name} {upvar 1 $name v; unset v}
proc maybe {name c} {upvar 1 $name v; if {$c} {set v 9}}
proc a {} {
    set m 1
    reset m
    puts $m           ;# flagged — reset unset m
}
proc b {c} {
    maybe k $c
    puts $k           ;# flagged — maybe sets k only when c is true
}
proc d {c} {
    set k 1
    maybe k $c
    puts $k           ;# not flagged — k was set before the call
}
```

A procedure the analyser has no summary for — one that runs code it cannot
see, or names a variable it computes — is the assignment of every variable a
by-name argument names, as above.

Only a write to *your* frame counts: `upvar #0` writes a global, `upvar 0` the
callee's own local, and `upvar 2` your caller's caller.

When the name cannot be worked out — `uplevel 1 $script`, a computed
`upvar` target, or `argparse`, which names its variables from its own
definition list — the procedure could write *any* of your variables, so
`W210` goes silent for the whole calling procedure, exactly as it does for a
computed name.

A script that spells its names is not one of those. After a call to
`proc F {} {uplevel 1 [list set from 1]}`, or to one running
`uplevel 1 {set from 1}`, only `from` counts as set, and a read of any other
variable nothing set is still flagged:

```tcl
proc F {} {uplevel 1 [list set from 1]}
proc a {} {
    F
    puts $from        ;# not flagged — F sets from
    puts $nodata      ;# flagged — nothing sets nodata
}
```

The script must be readable for this: `uplevel 1 [list set from $value]`
builds it from a value only known at run time, so it counts as unknown and
`W210` stays silent as above.

Note the difference between `eval` and `uplevel`: `eval $script` runs in the
procedure that writes it, so it can set that procedure's own locals;
`uplevel 1 $script` runs one frame up, so it cannot.

## A name only the body of a `catch` sets

A `catch` runs its body until the first error, so a name only the body sets may
still be unset after it, and a read of the name there is flagged — whether the
analyser keeps the `catch` as one statement or inlines it:

```tcl
catch { set x 1 }
puts $x            ;# flagged — the body may stop before it sets x
```

A name set before the `catch`, and the variables the `catch` itself assigns (its
result and options variables), are set however the body ends and are not
flagged.

## Code the analyser cannot see may have set the name

A call to a command the analyser cannot see — a `source`, a procedure defined in
another file, a command whose name is computed — can create a global the file
has not set by then. A read of a name nothing in the file has set, after such a
call, is not flagged:

```tcl
source other.tcl
puts $g            ;# not flagged — other.tcl may have set g
```

That stays true where the file sets the name only after the call, on some
paths: in the loop the read sits in, or in one branch of an `if`. On the other
paths the name still holds whatever the call left:

```tcl
foo                ;# defined in another file
while {1} {
    puts $g        ;# not flagged — foo may have set g
    if {$g == 1} break
    set g 1
}
```

The same holds after a `catch` whose body runs such a call. Inside a procedure
the silence is per name. A `source` runs its file in the procedure's own frame,
so a read after it is not flagged. A procedure the analyser cannot see — one
defined in another file, or `upvar` reached through an alias — sets a local of
yours through `upvar 1` under a name it is given, so only the names the call
spells as words of its own stop being flagged:

```tcl
proc build {} {
    setdef options name blue  ;# setdef lives in another file
    puts $options             ;# not flagged — setdef is handed `options`
    puts $other               ;# flagged — setdef is not handed `other`
}
```

The call has to come first on every path to the read. These are still flagged: a
read in the words of the call itself (`foo $g`), a call on one branch of an `if`
only, a read with no such call ahead of it at all (`puts $g` on its own), a name
the file sets on some other path (`if {$argc} {set g 1}` before the call), and,
in a procedure, a name the call does not spell.

A command a [stub](../kcs-howto-annotate-commands-with-stubs.md) declares is one
the analyser cannot see until the stub states what the command does to the
caller's variables. A plain stub — every argument a value, name, pattern or
channel, no flag but `-pure` or `-unsafe` — with `-frame own` or `-frame none`
sets nothing in the procedure that calls it, so a read after the call of a name
nothing has set is flagged; with `-frame caller` it may set any variable of that
procedure, as `argparse` does, so no read of an unset name in the procedure is
flagged:

```tcl
# tcl-lsp: stubs-begin
# tcl-lsp: stub db_query {sql} -frame own
# tcl-lsp: stub db_bind {spec} -frame caller
# tcl-lsp: stubs-end

proc a {} {
    db_query {select 1}
    puts $row              ;# flagged — db_query sets nothing here
}
proc b {} {
    db_bind {row count}
    puts $row              ;# not flagged — db_bind may have set row
}
```

## A `return` value is read like any other word

Every rule on this page applies to every read, wherever it sits: a word of a
command, a branch condition, or the value of a `return`. A `return $x` is
flagged exactly where `puts $x` in the same place would be, and silenced by
the same guards, aliases and calls. `W213` (an `unset` of a variable that
may not exist) is decided by the same check.

## Class variables and properties that nothing sets

In Tcl 9, `classvariable` links a name without giving it a value, and an
`oo::configurable` property has none until something sets it:

```tcl
oo::class create C {method m {} {classvariable nope; puts $nope}}
[C new] m                       ;# $nope is flagged
oo::configurable create P {property size}
puts [[P new] configure -size]  ;# -size is flagged
```

These are flagged only where no other word of the file names the variable and
no command computes a variable name.

## How to suppress

Add `# noqa: W210` on the line **above** the offending command.

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
- [liveness](../../GLOSSARY.md#liveness)
- Related codes: `W211`, `W213`, `W220`
