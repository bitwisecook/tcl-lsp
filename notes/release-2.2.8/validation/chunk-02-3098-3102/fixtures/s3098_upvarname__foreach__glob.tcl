package require tcltest
namespace import ::tcltest::*
proc Make {n} {upvar 1 $n a; set a 1}
foreach i {1 2} {Make absent}
puts $absent
