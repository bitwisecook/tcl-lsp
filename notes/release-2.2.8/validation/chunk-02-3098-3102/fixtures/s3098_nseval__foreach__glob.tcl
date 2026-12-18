package require tcltest
namespace import ::tcltest::*
proc Make {} {namespace eval :: {set absent 1}}
foreach i {1 2} {Make}
puts $absent
