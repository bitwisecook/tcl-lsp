package require tcltest
namespace import ::tcltest::*
proc Make {} {namespace eval :: {set absent 1}}
rename Make Make2
Make2
puts $absent
