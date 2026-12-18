package require tcltest
namespace import ::tcltest::*
interp alias {} Make {} set ::absent 1
if {[llength $::argv] > 5} {Make}
puts $absent
