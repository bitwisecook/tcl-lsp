package require tcltest
namespace import ::tcltest::*
proc Make {} {}
if {[llength $::argv] > 5} {Make}
puts $absent
