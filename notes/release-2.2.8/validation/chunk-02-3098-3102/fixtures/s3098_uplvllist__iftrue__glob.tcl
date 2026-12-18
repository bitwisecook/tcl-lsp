package require tcltest
namespace import ::tcltest::*
proc Make {} {uplevel 1 [list set absent 1]}
if {1} {Make}
puts $absent
