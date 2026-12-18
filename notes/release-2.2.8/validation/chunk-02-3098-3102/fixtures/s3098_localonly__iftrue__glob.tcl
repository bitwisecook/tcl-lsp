package require tcltest
namespace import ::tcltest::*
proc Make {} {set absent 1}
if {1} {Make}
puts $absent
