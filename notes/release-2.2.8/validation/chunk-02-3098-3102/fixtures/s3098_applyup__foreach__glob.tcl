package require tcltest
namespace import ::tcltest::*
proc Make {} {apply {{} {uplevel 2 {set absent 1}}}}
foreach i {1 2} {Make}
puts $absent
