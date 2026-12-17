package require tcltest
namespace import ::tcltest::*
proc Make {args} {return obj}
foreach i {1 2} {Make new}
puts $absent
