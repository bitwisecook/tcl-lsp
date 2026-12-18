package require tcltest
namespace import ::tcltest::*
proc Make {} {upvar 1 absent a; set a 1}
if {[llength $::argv] > 5} {Make}
puts $absent
