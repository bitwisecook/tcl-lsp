package require tcltest
namespace import ::tcltest::*
proc Make {} {upvar 1 absent a; set a 1}
foreach i {1 2} {Make}
puts $absent
