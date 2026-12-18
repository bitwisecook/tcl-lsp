package require tcltest
namespace import ::tcltest::*
proc Make {} {set c set; $c ::absent 1}
if {[llength $::argv] > 5} {Make}
puts $absent
