package require tcltest
namespace import ::tcltest::*
proc Make {} {namespace eval :: {set absent 1}}
proc run {} {Make}
run
puts $absent
