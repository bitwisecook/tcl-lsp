package require tcltest
namespace import ::tcltest::*
proc Make {} {}
rename Make Make2
Make2
puts $absent
