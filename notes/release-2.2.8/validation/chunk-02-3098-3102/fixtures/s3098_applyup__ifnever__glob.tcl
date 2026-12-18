package require tcltest
namespace import ::tcltest::*
proc Make {} {apply {{} {uplevel 2 {set absent 1}}}}
if {[llength $::argv] > 5} {Make}
puts $absent
