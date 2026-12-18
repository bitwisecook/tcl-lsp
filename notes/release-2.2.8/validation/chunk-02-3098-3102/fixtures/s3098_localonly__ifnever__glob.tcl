package require tcltest
namespace import ::tcltest::*
proc Make {} {set absent 1}
if {[llength $::argv] > 5} {Make}
puts $absent
