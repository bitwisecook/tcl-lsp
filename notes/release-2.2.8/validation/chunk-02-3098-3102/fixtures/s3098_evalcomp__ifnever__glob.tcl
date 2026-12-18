package require tcltest
namespace import ::tcltest::*
proc Make {} {set v absent; eval set ::$v 1}
if {[llength $::argv] > 5} {Make}
puts $absent
