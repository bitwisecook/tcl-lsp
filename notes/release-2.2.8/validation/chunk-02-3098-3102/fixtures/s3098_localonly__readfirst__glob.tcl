package require tcltest
namespace import ::tcltest::*
proc Make {} {set absent 1}
puts $absent
Make
