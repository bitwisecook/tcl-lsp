package require tcltest
namespace import ::tcltest::*
proc Make {} {namespace eval :: {set absent 1}}
if {1} {Make}
puts $absent
