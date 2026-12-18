package require tcltest
namespace import ::tcltest::*
proc Make {} {apply {{} {set ::absent 1}}}
proc Make {args} {}
Make
puts $absent
