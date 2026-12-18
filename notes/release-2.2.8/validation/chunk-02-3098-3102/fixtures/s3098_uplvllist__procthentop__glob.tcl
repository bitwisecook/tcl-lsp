package require tcltest
namespace import ::tcltest::*
proc Make {} {uplevel 1 [list set absent 1]}
proc run {} {Make}
run
puts $absent
