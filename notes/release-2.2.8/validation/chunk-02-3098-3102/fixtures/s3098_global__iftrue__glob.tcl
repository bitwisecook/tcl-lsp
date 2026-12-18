package require tcltest
namespace import ::tcltest::*
proc Make {} {global absent; set absent 1}
if {1} {Make}
puts $absent
