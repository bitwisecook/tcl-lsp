package require tcltest
namespace import ::tcltest::*
proc Make {} {}
proc run {} {Make}
run
puts $absent
