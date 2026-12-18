package require tcltest
namespace import ::tcltest::*
proc Make {} {set absent 1}
proc Make {args} {}
Make
puts $absent
