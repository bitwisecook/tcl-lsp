package require tcltest
namespace import ::tcltest::*
proc Make {} {set cmd {set ::absent 1}; {*}$cmd}
if {[llength $::argv] > 5} {Make}
puts $absent
