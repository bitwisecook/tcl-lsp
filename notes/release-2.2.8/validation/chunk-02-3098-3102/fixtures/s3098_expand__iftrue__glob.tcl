package require tcltest
namespace import ::tcltest::*
proc Make {} {set cmd {set ::absent 1}; {*}$cmd}
if {1} {Make}
puts $absent
