package require tcltest
namespace import ::tcltest::*
proc Make {args} {return obj}
Make new
puts $absent
