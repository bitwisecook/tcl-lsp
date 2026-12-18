package require tcltest
namespace import ::tcltest::*
proc Make {} {eval [list set ::absent 1]}
if {[llength $::argv] > 5} {Make}
puts $absent
