package require tcltest
namespace import ::tcltest::*
proc Make {} {uplevel 1 {set absent 1}}
if {[llength $::argv] > 5} {Make}
puts $absent
