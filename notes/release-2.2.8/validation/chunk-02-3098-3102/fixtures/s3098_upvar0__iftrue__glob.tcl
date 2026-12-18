package require tcltest
namespace import ::tcltest::*
proc Make {} {upvar #0 absent a; set a 1}
if {1} {Make}
puts $absent
