package require tcltest
namespace import ::tcltest::test
proc Make {args} {return obj}
set q [Make new]
puts $absent
