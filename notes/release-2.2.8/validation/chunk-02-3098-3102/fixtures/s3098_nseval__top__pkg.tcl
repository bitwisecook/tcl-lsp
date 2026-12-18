package require tcltest
proc Make {} {namespace eval :: {set absent 1}}
Make
puts $absent
