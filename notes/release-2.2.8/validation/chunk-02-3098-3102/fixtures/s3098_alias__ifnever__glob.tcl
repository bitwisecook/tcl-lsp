package require tcltest
namespace import ::tcltest::*
proc Impl {} {set ::absent 1}
interp alias {} Make {} Impl
if {[llength $::argv] > 5} {Make}
puts $absent
