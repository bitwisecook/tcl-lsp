package require tcltest
namespace import ::tcltest::*
proc Make {n} {upvar 1 $n a; set a 1}
rename Make Make2
Make2 absent
puts $absent
