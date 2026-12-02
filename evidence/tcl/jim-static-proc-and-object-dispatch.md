# Jim Tcl procedure statics and object dispatch

## Question

Do successive calls to a Jim procedure share its static variable, and does a name returned by a Jim class constructor dispatch a method when used as a command word? These observations inform the Jim project’s analysis and navigation acceptance cases.

## Assumptions

Each interpreter ran the script as a file on native arm64 macOS on 2 December 2026 with `LC_ALL=C`, `TCL_LIBRARY` unset and no script arguments. Other inherited environment values were not recorded. Jim was built by `scripts/dev/ensure-jim-oracle.sh` from the repository’s Jim reference manifest. The built-in `oo` package was explicitly loaded for the object case.

## Script

```tcl-visible
proc nextValue {} {{value 0}} {incr value}
set seen {}
loop i 0 3 {lappend seen [nextValue]}
if {![string equal $seen {1 2 3}]} {error "unexpected static values: $seen"}
puts "[info patchlevel] loop and proc statics: $seen"
package require oo
class Widget {model unknown}
proc {Widget label} {} {return example}
set widget [Widget new]
if {![string equal [$widget label] example]} {error "instance dispatch failed"}
puts "instance dispatch: [$widget label]"
```

## Results

### Jim Tcl 0.84-15-g2f8e155

- Launch argv: `jimsh tcl-backport-jim-dispatch.tcl`
- Exit status: 0
- Standard error: empty
- Standard output:

```text-visible
0.84-15-g2f8e155 loop and proc statics: 1 2 3
instance dispatch: example
```
