package require tcltest
namespace import ::tcltest::*
proc Make {} {uplevel 1 [list set absent 1]}
foreach i {1 2} {Make}
puts $absent
