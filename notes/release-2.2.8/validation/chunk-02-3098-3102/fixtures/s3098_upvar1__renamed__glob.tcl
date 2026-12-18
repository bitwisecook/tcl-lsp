package require tcltest
namespace import ::tcltest::*
proc Make {} {upvar 1 absent a; set a 1}
rename Make Make2
Make2
puts $absent
