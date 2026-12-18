package require tcltest
proc Make {} {namespace eval :: {set absent 1}}
proc Make {args} {}
Make
puts $absent
