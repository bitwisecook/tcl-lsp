# Callback positions, command heads and expansion run their words

## Question

Does each of these run a script or command named by a variable: `after` (timed and idle), `namespace eval`, a `trace add variable` callback, `lsort -command`, a `proc` body, an `interp alias` target, a `switch -regexp` arm whose pattern does not anchor the end, a command word taken from a variable, and `exec {*}` with a redirection word? Does the last line read by a `while {[gets $f l] >= 0}` loop stay in `l`? The taint analyser reports nothing for a tainted value in any of these positions; these rows establish that each is a real execution path, for design [393](../../docs/design/registry/model/393-taint.md#code-sinks-callbacks-and-command-heads). The file does not measure the analyser.

## Assumptions

Each row used a fresh process on 2026-12-01 UTC with the exact script below on standard input, no command-line arguments, `LC_ALL=C` and a working directory holding the script as `callbacks.tcl`, which `GETS_LOOP` reads. `EXEC_EXPAND` writes `a` to the process's standard output through `>@stdout`. Tcl 8.4 has no `apply` and no `{*}`, so the rows that use them fail there for that reason. Other inherited environment details: Not recorded. Jim and BIG-IP were not run. Only Linux was run.

## Script

```tcl-visible
proc row {name script} {
    set code [catch {uplevel #0 $script} result]
    puts [list $name $code $result]
}
puts [list VERSION [info patchlevel]]
set ::hits {}
set x {lappend ::hits RAN}
row AFTER {after 0 $x; update; set ::hits}
set ::hits {}
row AFTER_IDLE {after idle $x; update; set ::hits}
set ::hits {}
row NAMESPACE_EVAL {namespace eval ::n $x; set ::hits}
set ::hits {}
row TRACE_ADD {trace add variable ::tv write [list apply [list args $x]]; set ::tv 1; set ::hits}
set ::hits {}
row LSORT_COMMAND {lsort -command [list apply [list {a b} "$x; return 0"]] {b a}; set ::hits}
set ::hits {}
row PROC_BODY {proc q {} $x; q; set ::hits}
set ::hits {}
row INTERP_ALIAS {interp alias {} qa {} {*}$x; qa; set ::hits}
set ::hits {}
row SWITCH_REGEXP_BODY {switch -regexp -- "1;rm" {{^[0-9]+} {lappend ::hits BODY}}; set ::hits}
set ::hits {}
row COMMAND_HEAD {set c lappend; $c ::hits HEAD; set ::hits}
set ::hits {}
row EXEC_EXPAND {exec {*}[list echo a >@stdout]; set ::hits}
row GETS_LOOP {set f [open callbacks.tcl]; gets $f l0; while {[gets $f l] >= 0} { if {[string match {puts*} $l]} break }; close $f; set l}
```

## Results

### Tcl 8.4.20

- Launch argv: `tclsh8.4`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 8.4.20
AFTER 0 RAN
AFTER_IDLE 0 RAN
NAMESPACE_EVAL 0 RAN
TRACE_ADD 1 {can't set "::tv": invalid command name "apply"}
LSORT_COMMAND 1 {invalid command name "apply"}
PROC_BODY 0 RAN
INTERP_ALIAS 1 {extra characters after close-brace}
SWITCH_REGEXP_BODY 0 BODY
COMMAND_HEAD 0 HEAD
EXEC_EXPAND 1 {extra characters after close-brace}
GETS_LOOP 0 {puts [list VERSION [info patchlevel]]}
```

- Standard error: empty

### Tcl 8.5.19

- Launch argv: `tclsh8.5`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 8.5.19
AFTER 0 RAN
AFTER_IDLE 0 RAN
NAMESPACE_EVAL 0 RAN
TRACE_ADD 0 RAN
LSORT_COMMAND 0 RAN
PROC_BODY 0 RAN
INTERP_ALIAS 0 RAN
SWITCH_REGEXP_BODY 0 BODY
COMMAND_HEAD 0 HEAD
a
EXEC_EXPAND 0 {}
GETS_LOOP 0 {puts [list VERSION [info patchlevel]]}
```

- Standard error: empty

### Tcl 8.6.18

- Launch argv: `tclsh8.6`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 8.6.18
AFTER 0 RAN
AFTER_IDLE 0 RAN
NAMESPACE_EVAL 0 RAN
TRACE_ADD 0 RAN
LSORT_COMMAND 0 RAN
PROC_BODY 0 RAN
INTERP_ALIAS 0 RAN
SWITCH_REGEXP_BODY 0 BODY
COMMAND_HEAD 0 HEAD
a
EXEC_EXPAND 0 {}
GETS_LOOP 0 {puts [list VERSION [info patchlevel]]}
```

- Standard error: empty

### Tcl 9.0.4

- Launch argv: `tclsh9.0`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 9.0.4
AFTER 0 RAN
AFTER_IDLE 0 RAN
NAMESPACE_EVAL 0 RAN
TRACE_ADD 0 RAN
LSORT_COMMAND 0 RAN
PROC_BODY 0 RAN
INTERP_ALIAS 0 RAN
SWITCH_REGEXP_BODY 0 BODY
COMMAND_HEAD 0 HEAD
a
EXEC_EXPAND 0 {}
GETS_LOOP 0 {puts [list VERSION [info patchlevel]]}
```

- Standard error: empty

### Tcl 9.1.0

- Launch argv: `tclsh9.1`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 9.1.0
AFTER 0 RAN
AFTER_IDLE 0 RAN
NAMESPACE_EVAL 0 RAN
TRACE_ADD 0 RAN
LSORT_COMMAND 0 RAN
PROC_BODY 0 RAN
INTERP_ALIAS 0 RAN
SWITCH_REGEXP_BODY 0 BODY
COMMAND_HEAD 0 HEAD
a
EXEC_EXPAND 0 {}
GETS_LOOP 0 {puts [list VERSION [info patchlevel]]}
```

- Standard error: empty
