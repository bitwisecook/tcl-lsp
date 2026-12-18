package require tcltest
namespace import ::tcltest::*
proc Make {} {eval "set ::absent 1"}
Make
Make
puts $absent
