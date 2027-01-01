# KCS: W123 — Is this command unresolved?

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

default

## Question

Why does the analyser flag a command it cannot resolve?

## Why

A command the analyser cannot find in the registry, user procs, or unknown handler will likely fail at runtime.

## Symptoms

- A hint underline under the command name, with the message "Unknown command
  'unknownCmd'; did you mean 'unknown'?" — the "did you mean" tail appears only
  when a close match exists.
- Where the call makes tcl-lsp forget the variables it holds, the message goes
  on: "The call widens the variables held at it, in a procedure's own frame
  its locals; a `# tcl-lsp: stub unknownCmd {…} -frame own` (or `-frame
  none`) declaration keeps them when every argument is a value, name, pattern
  or channel and no flag but `-pure` or `-unsafe` is set." See
  [the call widens the variables held at it](#the-call-widens-the-variables-held-at-it).

## Example that triggers it

```tcl
unknownCmd $arg
```

The analyser reports **`W123`** on `unknownCmd`.

Where a list in braces starts the call, its first element is the command:
`{*}{unknownCmd 1}` is reported on `unknownCmd`.

In `expr {unlisted_function(1)}`, W123 highlights `unlisted_function`
when the analyser cannot resolve it as an expression function. For a
BIG-IP 21.1.0.1 target, the diagnostic cites the observed rule-load
failure and the separate follow-up where caught calls loaded and failed
at evaluation. The same target also flags the tested functions that the
appliance could not evaluate, including `sin` and `sqrt`. [BIG-IP parser measurements](../../design/f5/bigip-irule-parser-measurements.md#rejected-by-irules-legal-in-stock-tcl) · [BIG-IP 21 follow-up results](https://github.com/bitwisecook/tcl-lsp/blob/3083007c59d68874f7b43e0e50b68c11749fbc65/docs/design/f5/bigip-21-follow-up-results.md#load-2-math-function-lookup-vs-evaluation)

For a `gtm rule` targeting that release, W123 uses the function observations
from GTM `DNS_REQUEST` and `LB_SELECTED`. The GTM probe loaded successfully
and reported `sin` as unavailable at evaluation. [GTM appliance observations](https://github.com/bitwisecook/tcl-lsp/blob/bigip-21-analysis-probes/docs/design/f5/bigip-21-follow-up-results.md#scope-1-addendum--gtm-vocabulary-on-a-real-gtm-listener-slot-1)

A proc, class, `rename` target, or `interp alias` that was renamed or
deleted away, with no later re-establishment under the same name, is also
unresolved — calling it fails `invalid command name` at runtime just like
a name that was never defined:

```tcl
proc helper {} { return 1 }
rename helper {}
proc caller {} { helper }
```

The analyser reports **`W123`** on `helper` inside `caller`. Defining a
fresh `helper` (or `rename`-ing a different command to that name) after
the deletion re-establishes it and clears the warning for later calls. A
top-level call between the deletion and the new definition still draws
W123, because the name does not exist when that call runs:

```tcl
proc helper {} { return first }
rename helper {}
catch {helper}               ;# W123: invalid command name "helper"
proc helper {} { return revived }
helper                       ;# fine
```

The same holds for each old name in a `rename` chain. After
`rename helper saved` and `rename saved current`, a call to `saved` draws
W123, and go-to-definition and hover offer nothing there. The settled
editor and `tcl diag` agree.

An object's command goes with the object. Once `destroy` has run, a call to
the object is flagged, and destroying a class takes its instances and
subclasses with it:

```tcl
oo::class create Counter { method bump {} { return 1 } }
Counter create hits
hits bump
hits destroy
hits bump                    ;# W123: invalid command name "hits"
```

Nothing is claimed when the object may survive: `destroy` written in a branch
or a proc body, a `destroy` method of your own on the object, its class, an
ancestor or a mixin, or a later `Counter create hits`.

## What does not trigger it

A call the file demonstrably makes *before* the deletion is fine, even when it
is written inside a proc body. The analyser follows the chain of enclosing
definitions: if a top-level call reaches the proc before the deletion runs,
the nested call resolved when it ran.

```tcl
proc helper {} { return hi }
proc inner {} { helper }
proc outer {} { inner }
outer
rename helper {}
```

Nothing is flagged: `outer` runs on the fourth line, which runs `inner`, which
runs `helper` — all before the rename.

The chain only follows call sites guaranteed to run. A call inside an `if`, a
loop, or a `switch` arm proves nothing about whether the enclosing proc
reaches it, so it does not silence a warning on a later call:

```tcl
proc helper {} { return hi }
proc b {} { helper }
proc a {} { if {0} { b } }
a
rename helper {}
b
```

The analyser reports **`W123`** on `helper` inside `b`: the last line really
does fail with `invalid command name "helper"`.

A `rename` or deletion inside an `if`, a loop, or a `switch` arm is treated
the same way in the other direction. Because it might never run, it is not
proof that the command is gone:

```tcl
oo::class create Dog {
    method bark {} { return woof }
}
if {0} { rename Dog {} }
Dog new
```

Nothing is flagged on `Dog`. The rule is about where the `rename` is written,
not whether the branch is taken: `if {1} { rename Dog {} }` behaves the same.

A name vacated by a `rename` is still flagged even though the command survives
under its new name. `rename Dog Cat` moves the class to `Cat`; `Dog new`
afterwards fails with `invalid command name "Dog"`. The same holds when the
name is written absolutely: after `rename ::Dog {}`, `::Dog new` is flagged
until a later `oo::class create ::Dog` recreates it. Other qualified names
(`ns::cmd`) are not checked.

A procedure that a factory call creates is known once that call has run
(#2143). The body may be a literal or a `subst -nocommands` template:

```tcl
proc Configure {name default} {
    proc $name {x} [subst -nocommands {return $default}]
}
Configure port 8080
puts [port ignored]
```

Nothing is flagged on `port`; tclsh prints `8080`. A call to `port` written
before the `Configure` line is still flagged, because it really fails with
`invalid command name "port"`, and so is one after `rename port {}`. A call
inside a procedure body is not. `expr {port(1)}` is still flagged too: a math
function resolves in `::tcl::mathfunc`, where the factory defined nothing.

The factory call must stand at the top level of the file and its words must be
literal. The name is worked out from them, so `proc get_$name …` counts too. A
factory that is declared twice, or whose earlier statements cannot be read, is
not followed. Hover and go to definition on `port` show the `Configure` call.

## Commands defined in another file

The check reads one file at a time, so a `proc` that lives in a sibling
file is not something it can see on its own. Three things make it visible.

Always on: a command an installed library auto-loads (`tclIndex`), and a
command defined by a package the file `package require`s. The package's
`pkgIndex.tcl` is found on the search path, including one the file builds for
itself with `lappend auto_path [file dirname [file dirname [info script]]]`.
That search follows Tcl's own rules: `set auto_path {…}` contributes one
directory per **list element** (`lappend` one per argument word), paths use
Tcl slash form so a Windows `[info script]` resolves against its own
directory, and `package require NAME 2.0` reads the release `package
vsatisfies` would pick.

Also always on: an `expr` math function the **workspace** defines. Nothing
below is reported:

```tcl
# helper.tcl
namespace eval tcl::mathfunc {
    proc Pi {} { return 3.141592653589793 }
}

# vector.tcl — no source, no package require
proc angle {dp} { return [expr {Pi()}] }
```

`expr` looks a function up in `::tcl::mathfunc`, one table per interpreter, so
a workspace that defines `Pi` there defines the one `Pi` every `expr` in it
can call — hence no setting. The match is exact for the same reason: a `proc`
named `Pi` in another namespace is a different command that `expr {Pi()}`
cannot reach, and the report stands.

Off by default, opt in with `tclLsp.features.crossFileResolution`: every
`proc` and class the **workspace** defines, whether or not anything links the
two files. It is a setting because a workspace is not always one program — two
unrelated scripts in the same folder each have their own `helper`.

A name nothing in the workspace defines is still reported either way.

## The quick fix and the report always agree

The "did you mean …?" quick fix is offered only where the report itself is.
If any rule above resolved the name, both are gone — accepting one would
otherwise rewrite working code, turning `expr {Pi()}` into `expr {ni()}`.

## What a `proc unknown` changes

Defining your own `unknown` handler at **global** scope switches the check off
for the whole file: Tcl sends every unresolved command word to that handler,
so no name can be proved unresolved.

```tcl
proc unknown {cmd args} { exec $cmd {*}$args }
totallyBogusCommand
```

Nothing is flagged here.

A `proc unknown` written **inside a namespace** is an ordinary procedure
that happens to share the name, and changes nothing:

```tcl
namespace eval ::mylib {
    proc unknown {cmd args} { exec $cmd {*}$args }
}
totallyBogusCommand
```

The analyser still reports **`W123`** on `totallyBogusCommand`, and running it
really does fail: Tcl consults `::unknown` for a bare unresolved word whatever
the calling namespace. For a per-namespace handler use `namespace unknown
NAME`, which the analyser models separately.

## Commands that only resolve inside a TclOO method

`link`, `my`, `next`, `nextto`, `self`, and `classvariable` are reachable only
from inside a method body — a `method`, `constructor`, `destructor`,
class-side method, or `oo::objdefine method`. Anywhere else they really are
unresolved:

```tcl
# tcl-dialect: tcl9.0
link foo
```

The analyser reports **`W123`** on `link`, and running it fails with `invalid
command name "link"`. The same call inside a method body is fine, as is the
fully qualified `::oo::Helpers::link`, a real command everywhere.

The same holds for a helper you add yourself. A `proc ::oo::Helpers::callback`
is found by bare name inside a method, and where a `namespace path` or
`namespace eval` reaches `::oo::Helpers`, but not at the top level or in an
ordinary proc, where `callback` is flagged. A script that runs in a namespace
the source does not name, such as an `uplevel` body, is left alone.

An `apply` lambda inside a method body does **not** count: `apply` runs its
body in the global namespace, so the object context is gone.

A Tcl 9 class `initialise` / `initialize` body is **not** flagged, even though
only `my` works there. That body runs in the class object's own namespace, so
the words are found — calling one fails with `self may only be called from
inside a method`, a different error. Completion and hover still decline to
offer them there.

For the full rule, see
[Where can I call `my`, `next`, `self`, and `link`?](../kcs-qa-where-can-i-call-my-next-self-and-link.md).

A built-in `expr` math function (`sin`, `max`, `abs`, …) called with
function-call syntax inside `expr` resolves to the command it dispatches to
(`::tcl::mathfunc::<name>`) and never draws `W123`, whether or not it has
also been overridden by a `proc ::tcl::mathfunc::<name>` in the file:

```tcl
set x [expr {sin(1.0) + max(1, 2, 3)}]
```

## Fix

```tcl
package require mypackage
mypackage::knownCmd $arg
```

Define the command, or use `package require` to load the package that provides it.

For a command whose source the analyser cannot see — a shared library, a C
extension, an EDA-vendor builtin — declare its shape with a
[stub](../kcs-howto-annotate-commands-with-stubs.md) instead. A stub also
declares which of its arguments are scripts, so `W123` then reports the
commands inside those scripts on their own merits.

## The call widens the variables held at it

A command tcl-lsp cannot find may still exist when the script runs — a
procedure the unknown handler or an autoloader brings in, a command a C
extension registers — and such a command can reach the frame that calls it
through `upvar 1` or `uplevel 1`, or set a global by name. So every variable
that frame holds at the call is unknown after it: in a procedure body, a method
body or an `apply` lambda its locals, at the top level the globals, in a
`namespace eval` body that namespace's variables. A condition on one is never
reported as always true or false
([`I230`](kcs-diagnostic-i230-constant-existence-check.md)), and a value stored
before the call is never reported as unused
([`W211`](kcs-diagnostic-w211-variable-set-not-used.md)). The message says so
wherever the call has that effect, and only there: a call in an `uplevel #0`
body inside a procedure, which runs when the procedure does, is accounted for
at the procedure's own calls instead, and its message ends without the
sentence.

```tcl
set g 5
db_query x                                  ;# W123, with the sentence
if {$g == 5} {puts five} else {puts other}  ;# no I230: g may have changed
```

When the command runs in a frame of its own, a stub that says so keeps them:

```tcl
# tcl-lsp: stubs-begin
# tcl-lsp: stub db_query {sql} -frame own
# tcl-lsp: stubs-end

proc q {} {
    set g 5
    db_query {select 1}
    if {$g == 5} {puts five} else {puts other}   ;# I230: always true
}
```

A stub without `-frame`, or one whose arguments include a script, an
expression, a callback or a variable, or that sets another flag, keeps the
call widening. See
[`-frame`](../kcs-howto-annotate-commands-with-stubs.md#what-the-command-does-to-the-callers-variables--frame).

## How to suppress

Add `# noqa: W123` on the line **above** the offending command.

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
- [command walk](../../GLOSSARY.md#command-walk)
- Related codes: `W120`, `W307`
