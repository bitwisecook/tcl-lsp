package require tcltest
proc Make {} {namespace eval :: {set absent 1}}
Make
proc show {} {puts $::absent}
show
