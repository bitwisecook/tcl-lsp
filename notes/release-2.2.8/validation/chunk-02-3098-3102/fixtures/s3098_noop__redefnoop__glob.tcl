package require tcltest
namespace import ::tcltest::*
proc Make {} {}
proc Make {args} {}
Make
puts $absent
