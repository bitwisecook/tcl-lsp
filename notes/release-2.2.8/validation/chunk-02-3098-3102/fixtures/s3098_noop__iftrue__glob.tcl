package require tcltest
namespace import ::tcltest::*
proc Make {} {}
if {1} {Make}
puts $absent
