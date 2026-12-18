package require tcltest
proc Make {} {namespace eval :: {set absent 1}}
if {[llength $::argv] > 5} {Make}
puts $absent
