package require tcltest
namespace import ::tcltest::*
proc Make {} {uplevel #0 {set absent 1}}
if {1} {Make}
puts $absent
