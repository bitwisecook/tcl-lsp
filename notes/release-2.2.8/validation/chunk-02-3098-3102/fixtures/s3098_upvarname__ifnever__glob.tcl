package require tcltest
namespace import ::tcltest::*
proc Make {n} {upvar 1 $n a; set a 1}
if {[llength $::argv] > 5} {Make absent}
puts $absent
